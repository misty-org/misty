// Adapted from T3 Code's scoped archive mutation and undo in useThreadActions.ts
// (3230a8a3, MIT © 2026 T3 Tools Inc.). Archive only changes this reader's list.
import { useCallback, useLayoutEffect, useRef, useState } from "react";
import { notify } from "@misty/ui";
import { useAgentAccountId } from "@/features/agents";
import { useProfileWindowStore } from "@/features/app-windows";
import { useWindowSpace } from "@/features/spaces/components/space-row/use_window_space";
import { spaceRequest } from "@/features/spaces/api/api";
import { mutateState, readDeviceState } from "@/features/settings";
import { isRunning, type HubThreadRow } from "./hub_live";

export type ArchiveScope = {
  key: string;
  account: string;
  spaceId: string;
  personal: boolean;
  name: string;
};
type ThreadRef = Pick<HubThreadRow, "id" | "conversation_id" | "space_id">;
export type ArchiveRow = ThreadRef &
  Pick<HubThreadRow, "title" | "group_name" | "agent_id" | "archived_at">;
type LocalReference = Pick<ThreadRef, "id" | "conversation_id"> & { archived_at: string };
type LocalArchive = { threads: LocalReference[] };
const eventName = "misty:thread-archive-changed";
const reference = (row: ThreadRef) => JSON.stringify([row.conversation_id, row.id]);
const storageKey = (key: string) => "thread-archive.v1:" + key;

export function useArchiveScope(): ArchiveScope | undefined {
  const account = useAgentAccountId();
  const profile = useProfileWindowStore((state) => state.profile.id);
  const space = useWindowSpace();
  if (
    !account ||
    !profile ||
    !space ||
    !space.id ||
    (space.is_personal && space.owner_user_id !== account)
  )
    return;
  const personal = !!space.is_personal;
  return {
    account,
    spaceId: space.id,
    personal,
    name: space.name,
    key: JSON.stringify([account, profile, space.id, personal]),
  };
}

export function archiveUnavailable(row: HubThreadRow) {
  if (isRunning(row)) return "Wait for this run to finish before archiving.";
  if (row.queued) return "Finish queued messages before archiving.";
  if (row.importing) return "Finish importing this thread before archiving.";
}

function readReferences(state: LocalArchive | null): LocalReference[] {
  if (!state) return [];
  if (
    !Array.isArray(state.threads) ||
    state.threads.some(
      (row) =>
        !row ||
        typeof row.id !== "string" ||
        !row.id ||
        typeof row.conversation_id !== "string" ||
        !row.conversation_id ||
        !Number.isFinite(Date.parse(row.archived_at)),
    )
  )
    throw new Error("Invalid archive");
  return state.threads;
}

// Personal archive placement never leaves this profile. Avoid persisting thread
// names or messages in settings. Labels are supplied only by this session's
// readable Personal organizer, keyed by account, profile, Space and channel.
let labelsFor: string | undefined;
const labels = new Map<string, Pick<ArchiveRow, "title" | "group_name" | "agent_id">>();
export function usePersonalArchive(
  scope: ArchiveScope | undefined,
  visible?: readonly HubThreadRow[] | null,
) {
  const key = scope?.personal ? scope.key : undefined;
  const [state, setState] = useState<{ key: string; rows?: LocalReference[]; error?: string }>();
  const generation = useRef<symbol | undefined>(undefined);
  const reload = useCallback(async () => {
    if (!key) return;
    const version = Symbol();
    generation.current = version;
    try {
      const { state } = await readDeviceState<LocalArchive>(storageKey(key));
      if (version === generation.current) setState({ key, rows: readReferences(state) });
    } catch {
      if (version === generation.current)
        setState({ key, error: "Couldn’t load the archive on this device." });
    }
  }, [key]);
  useLayoutEffect(() => {
    if (labelsFor !== key) {
      labels.clear();
      labelsFor = key;
    }
    if (!key) return;
    if (visible) {
      for (const row of visible)
        labels.set(reference(row), {
          title: row.title,
          group_name: row.group_name,
          agent_id: row.agent_id,
        });
    }
  }, [key, visible]);
  useLayoutEffect(() => {
    if (!key) return;
    void reload();
    return () => {
      generation.current = undefined;
    };
  }, [key, reload]);
  const current = key && state?.key === key ? state : undefined;
  const rows: ArchiveRow[] | undefined = current?.rows?.map((row) => ({
    id: row.id,
    conversation_id: row.conversation_id,
    archived_at: row.archived_at,
    title: "Personal thread " + row.id.slice(-8),
    agent_id: null,
    ...(key === labelsFor ? labels.get(reference(row)) : undefined),
  }));
  const hidden = new Set(current?.rows?.map(reference));
  return {
    rows,
    reload,
    error: current?.error,
    isHidden: (row: ThreadRef) => hidden.has(reference(row)),
  };
}

async function setPlacement(
  scope: ArchiveScope,
  row: ThreadRef,
  archived: boolean,
  signal: AbortSignal,
) {
  if (!row.id || !row.conversation_id || (row.space_id && row.space_id !== scope.spaceId))
    throw new Error("Wrong thread");
  if (scope.personal) {
    const entry = {
      id: row.id,
      conversation_id: row.conversation_id,
      archived_at: new Date().toISOString(),
    };
    await mutateState<LocalArchive>(
      storageKey(scope.key),
      () => ({ threads: [] }),
      (state) => {
        signal.throwIfAborted();
        const threads = readReferences(state);
        const same = (item: LocalReference) => reference(item) === reference(row);
        if (archived === threads.some(same)) return state;
        return { threads: archived ? [entry, ...threads] : threads.filter((item) => !same(item)) };
      },
    );
    return;
  }
  const result = await spaceRequest<{ archived_at?: string | null }>(
    "/spaces/" +
      encodeURIComponent(scope.spaceId) +
      "/conversations/" +
      encodeURIComponent(row.conversation_id) +
      "/agent-threads/" +
      encodeURIComponent(row.id) +
      "/lifecycle",
    { method: "PATCH", body: JSON.stringify({ archived }), signal },
  );
  if (
    archived
      ? !result?.archived_at || !Number.isFinite(Date.parse(result.archived_at))
      : result?.archived_at !== null
  )
    throw new Error("Archive change not confirmed");
}

export function useArchiveActions(
  scope: ArchiveScope | undefined,
  reload: () => void | Promise<void>,
) {
  const [busy, setBusy] = useState(new Set<string>());
  const active = useRef<AbortController | null>(null);
  const pending = useRef(new Set<string>());
  const undo = useRef(new Map<string, { dismiss(): void; restore(): void }>());
  const key = scope?.key;
  useLayoutEffect(() => {
    if (!key) return;
    const controller = new AbortController();
    active.current = controller;
    const actions = undo.current;
    const refresh = (event: Event) => {
      const detail = (event as CustomEvent<{ key: string; id: string }>).detail;
      if (detail.key !== key) return;
      actions.get(detail.id)?.dismiss();
      actions.delete(detail.id);
      void reload();
    };
    window.addEventListener(eventName, refresh);
    return () => {
      controller.abort();
      window.removeEventListener(eventName, refresh);
      for (const action of actions.values()) action.dismiss();
      actions.clear();
    };
  }, [key, reload]);
  async function update(row: ThreadRef, archived: boolean) {
    const signal = active.current?.signal;
    const id = reference(row);
    if (!scope || !signal || signal.aborted || pending.current.has(id)) return;
    pending.current.add(id);
    setBusy(new Set(pending.current));
    try {
      await setPlacement(scope, row, archived, signal);
      if (signal.aborted) return;
      window.dispatchEvent(new CustomEvent(eventName, { detail: { key: scope.key, id } }));
      if (archived) {
        const restore = () => {
          if (signal.aborted || undo.current.get(id)?.restore !== restore) return;
          undo.current.delete(id);
          notice.dismiss();
          void update(row, false);
        };
        const notice = notify({
          message: "Thread archived. Find it in Settings → Archived.",
          action: { label: "Undo", onSelect: restore },
          onDismiss: () => {
            if (undo.current.get(id)?.restore === restore) undo.current.delete(id);
          },
        });
        undo.current.set(id, { dismiss: notice.dismiss, restore });
      } else notify({ message: "Thread restored." });
    } catch {
      if (!signal.aborted)
        notify({
          message: archived
            ? "Couldn’t archive this thread. Check for running or queued work."
            : "Couldn’t restore this thread. Refresh and try again.",
          tone: "error",
        });
    } finally {
      pending.current.delete(id);
      if (!signal.aborted) setBusy(new Set(pending.current));
    }
  }
  // Like T3 undoLatestThreadAction, use only live notices in the original scope.
  const undoLatest = () => {
    const latest = Array.from(undo.current.values()).at(-1);
    if (!latest || !active.current || active.current.signal.aborted) return false;
    latest.restore();
    return true;
  };
  return { busy: (row: ThreadRef) => busy.has(reference(row)), update, undoLatest };
}
