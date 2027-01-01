import { useEffect, useRef } from "react";
import { apiResponse } from "@api/client/request";
import { readAPIAuthToken } from "@api/client/session";
import {
  globalScopeKey,
  useNavigationOwner,
} from "@app/shell/shellModes";
import {
  getWorkspaceCatalog,
  replaceWorkspaceCatalog,
  subscribeWorkspaceCatalog,
  type LocalWorkspaceEntry,
} from "./workspaces/catalog";

import { canonicalJsonStringify } from "@misty/agent-kit/host/canonicalJson";
import { isElsewhere } from "@misty/core/project/remoteFolder";
import { useCurrentDeviceId } from "@features/account/remoteDevices";
import { getWorkspaceFolders } from "./workspaces/workspaceFolder";
import { subscribeAccountEvents } from "@api/accountEvents";
import { useSpacesStore } from "@features/spaces";
import { fetchWorkMetadata, leaveSpaces, mergeWorkspaces } from "@features/agents/work/catalog";
export { mergeWorkspaces };

export interface WorkSyncPayload {
  workspaces: LocalWorkspaceEntry[];
}

export interface WorkSyncSnapshot extends WorkSyncPayload {
  revision: number;
}

export type PushWorkSyncResult =
  { ok: true; snapshot: WorkSyncSnapshot } | { ok: false; conflict: WorkSyncSnapshot };

const PUSH_DEBOUNCE_MS = 2_500;
const FOCUS_REFRESH_MIN_MS = 15_000;

/** The server gives the keys back in another order, and that alone isn't a change. */
const serialize = ({ workspaces }: WorkSyncPayload) => canonicalJsonStringify(workspaces);

function normalizeSnapshot(raw: Partial<WorkSyncSnapshot> | null | undefined): WorkSyncSnapshot {
  return {
    revision: typeof raw?.revision === "number" && raw.revision >= 0 ? raw.revision : 0,
    workspaces: Array.isArray(raw?.workspaces) ? raw.workspaces : [],
  };
}

export async function fetchWorkSync(): Promise<WorkSyncSnapshot> {
  const raw = await fetchWorkMetadata<WorkSyncSnapshot>();
  return normalizeSnapshot(raw);
}

export async function pushWorkSync(
  expectedRevision: number,
  payload: WorkSyncPayload,
): Promise<PushWorkSyncResult> {
  const res = await apiResponse("/me/work-sync", {
    method: "PUT",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({
      expected_revision: expectedRevision,
      workspaces: payload.workspaces,
    }),
  });
  if (res.status === 409) {
    const body = (await res.json().catch(() => ({}))) as { current?: WorkSyncSnapshot };
    return { ok: false, conflict: normalizeSnapshot(body.current) };
  }
  if (!res.ok) {
    throw new Error(`Work sync failed (${res.status})`);
  }
  const snapshot = (await res.json()) as WorkSyncSnapshot;
  return { ok: true, snapshot: normalizeSnapshot(snapshot) };
}

/** This computer's list. Each workspace whose folder is here, or on a server this computer reaches, says so, for devices that open it from elsewhere. */
function readLocalPayload(scope: string, device: string | null): WorkSyncPayload {
  const folders = getWorkspaceFolders(scope) ?? {};
  return {
    workspaces: getWorkspaceCatalog(scope).items.map((item) =>
      device && folders[item.id] && !isElsewhere(folders[item.id]) && item.deviceId !== device
        ? { ...item, deviceId: device }
        : item,
    ),
  };
}

export function useWorkSync(enabled: boolean): void {
  const { account, profile, windowId } = useNavigationOwner();
  const device = useCurrentDeviceId();
  const revisionRef = useRef(0);
  const lastHashRef = useRef("");
  const applyingRef = useRef(false);
  const lastPullAtRef = useRef(0);

  useEffect(() => {
    if (!enabled || !account || account === "local" || !readAPIAuthToken()) return;
    const scope = globalScopeKey(account, profile, windowId);
    let disposed = false;
    let pushTimer: ReturnType<typeof setTimeout> | undefined;

    const applyRemote = (remote: WorkSyncSnapshot): WorkSyncPayload => {
      const local = readLocalPayload(scope, device);
      const workspaces = mergeWorkspaces(local.workspaces, remote.workspaces);
      applyingRef.current = true;
      try {
        const currentCatalog = getWorkspaceCatalog(scope);
        if (serialize({ workspaces: currentCatalog.items }) !== serialize({ workspaces })) {
          replaceWorkspaceCatalog(scope, { ...currentCatalog, items: workspaces });
        }
      } finally {
        applyingRef.current = false;
      }
      revisionRef.current = remote.revision;
      return { workspaces };
    };

    const pushNow = async (payload: WorkSyncPayload, allowRetry = true): Promise<void> => {
      if (disposed || !readAPIAuthToken()) return;
      const hash = serialize(payload);
      if (hash === lastHashRef.current) return;
      try {
        const result = await pushWorkSync(revisionRef.current, payload);
        if (disposed) return;
        if (result.ok) {
          revisionRef.current = result.snapshot.revision;
          lastHashRef.current = hash;
          return;
        }
        const merged = applyRemote(result.conflict);
        lastHashRef.current = serialize(result.conflict);
        if (allowRetry) await pushNow(merged, false);
      } catch {
        // Offline or transient network error; local Work remains unaffected.
      }
    };

    const pull = async () => {
      if (disposed || !readAPIAuthToken()) return;
      lastPullAtRef.current = Date.now();
      try {
        const remote = await fetchWorkSync();
        if (disposed) return;
        const remoteHash = serialize(remote);
        const merged = applyRemote(remote);
        const mergedHash = serialize(merged);
        lastHashRef.current = remoteHash;
        if (mergedHash !== remoteHash) {
          await pushNow(merged, true);
        }
      } catch {
        // Offline or server doesn't support /me/work-sync yet; stay quiet.
      }
    };

    const schedulePush = () => {
      if (applyingRef.current || disposed) return;
      clearTimeout(pushTimer);
      pushTimer = setTimeout(() => {
        void pushNow(readLocalPayload(scope, device), true);
      }, PUSH_DEBOUNCE_MS);
    };

    const onWake = () => {
      if (document.visibilityState === "hidden") return;
      if (Date.now() - lastPullAtRef.current < FOCUS_REFRESH_MIN_MS) return;
      void pull();
    };

    /** Puts away the workspaces of a Space the person is no longer in, once the list of Spaces is sure. */
    const names = new Map<string, string>();
    const putAway = () => {
      const { spaces, snapshotReady, referenceOnly, loading, error } = useSpacesStore.getState();
      for (const space of spaces) names.set(space.id, space.name);
      if (!snapshotReady || referenceOnly || loading || error) return;
      const current = getWorkspaceCatalog(scope);
      const joined = new Set(spaces.map((space) => space.id));
      const items = leaveSpaces(current.items, joined, (id) => names.get(id));
      if (items.some((item, at) => item !== current.items[at]))
        replaceWorkspaceCatalog(scope, { ...current, items });
    };

    void pull();
    const unsubCatalog = subscribeWorkspaceCatalog(schedulePush);
    putAway();
    const unsubSpaces = useSpacesStore.subscribe((state, before) => {
      if (state.spaces !== before.spaces || state.loading !== before.loading) putAway();
    });
    const unsubNews = subscribeAccountEvents(account, (event) => {
      if (event.topic === "workspaces" || event.topic === "reset") void pull();
    });
    window.addEventListener("focus", onWake);
    document.addEventListener("visibilitychange", onWake);

    return () => {
      disposed = true;
      clearTimeout(pushTimer);
      unsubCatalog();
      unsubSpaces();
      unsubNews();
      window.removeEventListener("focus", onWake);
      document.removeEventListener("visibilitychange", onWake);
    };
  }, [account, device, enabled, profile, windowId]);
}
