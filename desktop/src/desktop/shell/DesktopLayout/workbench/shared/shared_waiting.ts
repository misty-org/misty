import { useEffect, useMemo, useRef } from "react";
import { create } from "zustand";
import { notify } from "@misty/ui";
import { useAuth } from "@/features/account";
import { engineDisplayName } from "@/features/agents/engine_catalog";
import { useWindowSpace } from "@/features/spaces";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { memberOf, type SharedWorkspace } from "@misty/work/spaces/shared_workspaces";
import { useSharedChanges } from "./shared_events";
import { sharedRouteOf, sharedWorkspacePath } from "./shared_route";
import { loadSharedQueue, useSharedStore } from "./shared_store";
import { turnWaits } from "./shared_transcript";
import { useSharedWorkspaces } from "./use_shared_workspaces";

const lookAgainMs = 3_000;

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

  const waiting = useMemo(() => {
    const viewer = { id: userId, nameOf: () => "" };
    return joined.flatMap((workspace) => {
      const turn = queues[workspace.id]?.find(
        (item) => item.state === "running" && item.user_id === userId,
      );
      return turn && turnWaits(turn, viewer) ? [{ workspace, turn }] : [];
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
      if (workspace.id === shown) continue;
      const route = sharedWorkspacePath(workspace.space_id, workspace.id, turn.chat_id);
      notify({
        message: `${engineDisplayName(turn.engine_id)} is waiting for you in ${workspace.name}`,
        action: { label: "Open", onSelect: () => requestOpenRoute(route) },
      });
    }
  }, [shown, waiting]);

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
