import { useEffect, useRef } from "react";
import { onRealtimeMessage } from "@/api/realtime/realtime_extras";
import { refreshSpaceResource, setSpaceResource, useSpaceResource } from "@/features/spaces";
import type { SharedWorkspace } from "@misty/work/spaces/shared_workspaces";
import { sharedWorkspacesAPI } from "./shared_api";
import { useSharedChanges, type SharedChange } from "./shared_events";
import { loadSharedChats, loadSharedQueue, loadSharedTurns, useSharedStore } from "./shared_store";

const none: SharedWorkspace[] = [];
const turnRefreshMs = 5_000;
const presenceRefreshMs = 750;
const listPath = (spaceId: string) => `/spaces/${spaceId}/shared-workspaces`;

export const refreshSharedWorkspaces = (spaceId: string) =>
  refreshSpaceResource(listPath(spaceId), () => sharedWorkspacesAPI.list(spaceId));

/** Shows what the server answered right away, before its event arrives. */
export function keepSharedWorkspace(workspace: SharedWorkspace) {
  setSpaceResource<SharedWorkspace[]>(listPath(workspace.space_id), (known = []) =>
    known.some((item) => item.id === workspace.id)
      ? known.map((item) => (item.id === workspace.id ? workspace : item))
      : [...known, workspace],
  );
}

/** The shared workspaces of a Space, archived ones too. Follows who is there and what changes. */
export function useSharedWorkspaces(spaceId: string | undefined) {
  const found = useSpaceResource(spaceId ? listPath(spaceId) : null, () =>
    sharedWorkspacesAPI.list(spaceId!),
  );
  const later = useRef<ReturnType<typeof setTimeout>>(undefined);
  const presenceLater = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(
    () => () => {
      clearTimeout(later.current);
      later.current = undefined;
      clearTimeout(presenceLater.current);
      presenceLater.current = undefined;
    },
    [spaceId],
  );
  useEffect(() => {
    if (!spaceId) return;
    const schedule = () => {
      if (presenceLater.current) return;
      presenceLater.current = setTimeout(() => {
        presenceLater.current = undefined;
        void refreshSharedWorkspaces(spaceId).catch(() => undefined);
      }, presenceRefreshMs);
    };
    const stopStatus = onRealtimeMessage("status", schedule);
    const stopDevice = onRealtimeMessage("device.presence", schedule);
    const stopHost = onRealtimeMessage("host.presence", schedule);
    return () => {
      stopStatus();
      stopDevice();
      stopHost();
      clearTimeout(presenceLater.current);
      presenceLater.current = undefined;
    };
  }, [spaceId]);
  useSharedChanges(spaceId, ({ turnId }) => {
    if (!spaceId) return;
    const refresh = () => {
      clearTimeout(later.current);
      later.current = undefined;
      void refreshSharedWorkspaces(spaceId).catch(() => undefined);
    };
    // A working agent reports every second, and that rarely changes the list.
    if (!turnId) refresh();
    else later.current ??= setTimeout(refresh, turnRefreshMs);
  });
  return {
    workspaces: found.data ?? none,
    loaded: found.data !== undefined,
    error: found.error,
    reload: found.reload,
  };
}

const noChats: never[] = [];

/** One open workspace: its chats, its queue and the messages of the chat that shows, kept up to date. */
export function useOpenSharedWorkspace(
  spaceId: string,
  workspaceId: string,
  chatId: string | undefined,
) {
  const chats = useSharedStore((state) => state.chats[workspaceId]);
  const queue = useSharedStore((state) => state.queue[workspaceId]);
  const turns = useSharedStore((state) => (chatId ? state.turns[chatId] : undefined));
  const problem = useSharedStore((state) => state.problems[workspaceId]);
  const turnsProblem = useSharedStore((state) => (chatId ? state.problems[chatId] : undefined));

  useEffect(() => {
    void loadSharedChats(spaceId, workspaceId);
    void loadSharedQueue(spaceId, workspaceId);
  }, [spaceId, workspaceId]);
  useEffect(() => {
    if (chatId) void loadSharedTurns(spaceId, workspaceId, chatId);
  }, [chatId, spaceId, workspaceId]);

  useSharedChanges(spaceId, (change: SharedChange) => {
    if (change.workspaceId && change.workspaceId !== workspaceId) return;
    void loadSharedQueue(spaceId, workspaceId);
    if (!change.turnId) void loadSharedChats(spaceId, workspaceId);
    if (chatId && (!change.chatId || change.chatId === chatId))
      void loadSharedTurns(spaceId, workspaceId, chatId);
  });

  return {
    chats: chats ?? noChats,
    chatsLoaded: chats !== undefined,
    queue: queue ?? noChats,
    turns: turns?.turns ?? noChats,
    turnsLoaded: turns !== undefined,
    hasOlder: turns?.hasOlder ?? false,
    problem,
    turnsProblem,
    retry() {
      void loadSharedChats(spaceId, workspaceId);
      void loadSharedQueue(spaceId, workspaceId);
      if (chatId) void loadSharedTurns(spaceId, workspaceId, chatId);
    },
  };
}
