import { useEffect, useMemo, useRef } from "react";
import { create } from "zustand";
import { notify } from "@misty/ui";
import { useAuth } from "@/features/account";
import { engineDisplayName } from "@/features/agents/engine_catalog";
import { recordNotification } from "@/features/notifications";
import {
  spaceSharedWorkspaceEvent,
  useSpacesStore,
  useWindowSpace,
  type SpaceEvent,
} from "@/features/spaces";
import { shouldAlertDesktop } from "@/shared/lib/notification_preferences";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { memberOf, stopWords, type SharedWorkspace } from "@misty/work/spaces/shared_workspaces";
import { sharedWorkspacesAPI } from "./shared_api";
import { useSharedChanges } from "./shared_events";
import { sharedRouteOf, sharedWorkspacePath } from "./shared_route";
import { loadSharedQueue, useSharedStore } from "./shared_store";
import { turnWaits } from "./shared_transcript";
import { useSharedWorkspaces } from "./use_shared_workspaces";

const lookAgainMs = 3_000;

function memberNameOf(spaceId: string, userId: string): string {
  return (
    useSpacesStore.getState().membersBySpace[spaceId]?.find((member) => member.user_id === userId)
      ?.name || "A teammate"
  );
}

/** What runs in the workspaces this person is in. Everyone behind them waits while their agent asks, so say it. */
export function useSharedWaiting(
  spaceId: string | undefined,
  workspaces: readonly SharedWorkspace[],
  userId: string,
  shown: string | undefined,
): ReadonlySet<string> {
  const queues = useSharedStore((state) => state.queue);
  const joined = useMemo(
    () => workspaces.filter((item) => !item.archived_at && memberOf(item, userId)?.ready),
    [userId, workspaces],
  );
  const ids = joined.map((item) => item.id).join(" ");
  useEffect(() => {
    if (spaceId) for (const id of ids.split(" ")) if (id) void loadSharedQueue(spaceId, id);
  }, [ids, spaceId]);

  const later = useRef(new Map<string, ReturnType<typeof setTimeout>>());
  useEffect(() => {
    const timers = later.current;
    return () => {
      for (const timer of timers.values()) clearTimeout(timer);
      timers.clear();
    };
  }, [spaceId]);
  useSharedChanges(spaceId, ({ workspaceId }) => {
    for (const { id } of joined) {
      // The open one follows every change by itself.
      if (id === shown || (workspaceId && workspaceId !== id) || later.current.has(id)) continue;
      later.current.set(
        id,
        setTimeout(() => {
          later.current.delete(id);
          if (spaceId) void loadSharedQueue(spaceId, id);
        }, lookAgainMs),
      );
    }
  });

  // Listen for incoming teammate-waiting alerts pushed via Space realtime events.
  useEffect(() => {
    if (!spaceId || !userId) return;
    const onSharedEvent = (raw: Event) => {
      const event = (raw as CustomEvent<SpaceEvent>).detail;
      if (!event || event.space_id !== spaceId) return;
      const payload = event.payload as Record<string, unknown> | undefined;
      if (!payload || payload.waiting !== true) return;
      const actorId =
        typeof payload.actor_user_id === "string"
          ? payload.actor_user_id
          : (event.actor_user_id ?? "");
      if (actorId && actorId === userId) return;
      const targets = Array.isArray(payload.target_user_ids)
        ? payload.target_user_ids.filter((item): item is string => typeof item === "string")
        : [];
      if (targets.length > 0 && !targets.includes(userId)) return;
      const workspaceId = typeof payload.workspace_id === "string" ? payload.workspace_id : "";
      if (!workspaceId) return;
      const chatId = typeof payload.chat_id === "string" ? payload.chat_id : undefined;
      const turnId = typeof payload.turn_id === "string" ? payload.turn_id : "";
      const workspaceName =
        (typeof payload.workspace_name === "string" && payload.workspace_name) ||
        workspaces.find((w) => w.id === workspaceId)?.name ||
        "Shared workspace";
      const actorName =
        (typeof payload.actor_name === "string" && payload.actor_name) ||
        (actorId ? memberNameOf(spaceId, actorId) : "A teammate");
      const reason = typeof payload.reason === "string" ? payload.reason : "";
      const route = sharedWorkspacePath(spaceId, workspaceId, chatId);
      const title = `${actorName}'s agent is waiting in ${workspaceName}`;
      const body = reason ? stopWords(reason).title : "Needs your input in a shared workspace.";
      recordNotification({
        dedupeKey: `shared-teammate-waiting:${workspaceId}:${turnId || event.id}`,
        severity: "needs_action",
        source: "shared_workspace",
        title,
        body,
        route,
        actorName,
        playSound: true,
      });
      if (workspaceId !== shown && shouldAlertDesktop("needs_action")) {
        notify({
          message: title,
          action: { label: "Open", onSelect: () => requestOpenRoute(route) },
        });
      }
    };
    window.addEventListener(spaceSharedWorkspaceEvent, onSharedEvent);
    return () => window.removeEventListener(spaceSharedWorkspaceEvent, onSharedEvent);
  }, [shown, spaceId, userId, workspaces]);

  const waiting = useMemo(() => {
    const viewer = { id: userId, nameOf: () => "" };
    return joined.flatMap((workspace) => {
      const turn = queues[workspace.id]?.find(
        (item) => item.state === "running" && item.user_id === userId,
      );
      return turn && turnWaits(turn, viewer) ? [{ workspace, turn }] : [];
    });
  }, [joined, queues, userId]);

  // Teammates whose running turn is waiting while this person has a message queued behind them.
  const teammateBlocking = useMemo(() => {
    const viewer = { id: userId, nameOf: () => "" };
    return joined.flatMap((workspace) => {
      const queue = queues[workspace.id] ?? [];
      const myQueued = queue.some((item) => item.state === "queued" && item.user_id === userId);
      if (!myQueued) return [];
      const running = queue.find((item) => item.state === "running" && item.user_id !== userId);
      return running && turnWaits(running, viewer) ? [{ workspace, turn: running }] : [];
    });
  }, [joined, queues, userId]);

  const told = useRef(new Set<string>());
  useEffect(() => {
    const now = new Set(waiting.map(({ turn }) => turn.id));
    // It may ask again later in the same turn.
    for (const id of told.current) if (!now.has(id)) told.current.delete(id);
    for (const { workspace, turn } of waiting) {
      if (told.current.has(turn.id)) continue;
      told.current.add(turn.id);
      const route = sharedWorkspacePath(workspace.space_id, workspace.id, turn.chat_id);
      const title = `${engineDisplayName(turn.engine_id)} is waiting for you in ${workspace.name}`;
      recordNotification({
        dedupeKey: `shared-waiting:${workspace.id}:${turn.id}`,
        severity: "needs_action",
        source: "shared_workspace",
        title,
        body: "Shared workspace turn waiting for your answer.",
        route,
        playSound: workspace.id !== shown,
      });
      void sharedWorkspacesAPI
        .waitingAlert?.(workspace.space_id, workspace.id, {
          turn_id: turn.id,
          chat_id: turn.chat_id,
          reason: "waiting_for_input",
        })
        ?.catch?.(() => undefined);
      if (workspace.id === shown) continue;
      notify({
        message: title,
        action: { label: "Open", onSelect: () => requestOpenRoute(route) },
      });
    }
  }, [shown, waiting]);

  const toldTeammate = useRef(new Set<string>());
  useEffect(() => {
    const now = new Set(teammateBlocking.map(({ turn }) => turn.id));
    for (const id of toldTeammate.current) if (!now.has(id)) toldTeammate.current.delete(id);
    for (const { workspace, turn } of teammateBlocking) {
      if (toldTeammate.current.has(turn.id)) continue;
      toldTeammate.current.add(turn.id);
      const actorName = memberNameOf(workspace.space_id, turn.user_id);
      const route = sharedWorkspacePath(workspace.space_id, workspace.id, turn.chat_id);
      const title = `${actorName}'s ${engineDisplayName(turn.engine_id)} is waiting in ${workspace.name}`;
      recordNotification({
        dedupeKey: `shared-teammate-blocking:${workspace.id}:${turn.id}`,
        severity: "needs_action",
        source: "shared_workspace",
        title,
        body: "Your queued turn is waiting behind this agent.",
        route,
        actorName,
        playSound: workspace.id !== shown,
      });
      if (workspace.id !== shown && shouldAlertDesktop("needs_action")) {
        notify({
          message: title,
          action: { label: "Open", onSelect: () => requestOpenRoute(route) },
        });
      }
    }
  }, [shown, teammateBlocking]);

  const toldStopped = useRef(new Set<string>());
  useEffect(() => {
    for (const workspace of joined) {
      if (workspace.state !== "stopped" || !workspace.stopped_by_turn) continue;
      const key = `${workspace.id}:${workspace.stopped_by_turn}`;
      if (toldStopped.current.has(key)) continue;
      toldStopped.current.add(key);
      const route = sharedWorkspacePath(workspace.space_id, workspace.id);
      const words = stopWords(workspace.stop_reason);
      recordNotification({
        dedupeKey: `shared-stopped:${key}`,
        severity: "failure",
        source: "shared_workspace",
        title: `${workspace.name}: ${words.title}`,
        body: words.detail || words.line,
        route,
        playSound: workspace.id !== shown,
      });
    }
  }, [joined, shown]);

  return useMemo(() => new Set(waiting.map(({ workspace }) => workspace.id)), [waiting]);
}

/** The shared workspaces where this person's own agent waits for them. */
export const useSharedWaitingIds = create<{ ids: ReadonlySet<string> }>(() => ({ ids: new Set() }));

/** Watches the Space of this window, whatever page is open. */
export function SharedWaitingWatch({ route }: { route: string }): null {
  const spaceId = useWindowSpace()?.id;
  const { workspaces } = useSharedWorkspaces(spaceId);
  const userId = useAuth().user?.id ?? "";
  const ids = useSharedWaiting(spaceId, workspaces, userId, sharedRouteOf(route)?.workspaceId);
  useEffect(() => useSharedWaitingIds.setState({ ids }), [ids]);
  return null;
}
