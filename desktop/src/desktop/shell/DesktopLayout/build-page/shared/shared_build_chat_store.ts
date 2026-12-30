import { useEffect } from "react";
import { create } from "zustand";
import { apiRequest } from "@/api/client/request";
import { subscribeAccountEvents } from "@/api/account_events";
import { accountResets } from "@/features/account";
import { flushConversationUploadsNow, savedConversations } from "@/features/sessions";
import { useSpacesStore } from "@/features/spaces";
import { errorText } from "@/shared/lib/format";
import { saveConversation, putTurns } from "@misty/work/conversation/conversations_api";
import {
  compactTurn,
  turnStartedAt,
  type ConversationTurn,
} from "@misty/work/conversation/saved_turns";
import {
  createSharedBuildChatsApi,
  mergeSharedBuildTurns,
  saveChatShare,
  sharedBuildChatTopic,
  type BuildChatShareState,
  type SharedBuildChatChoice,
  type SharedBuildChatSummary,
  type SharedBuildChatTurn,
} from "@misty/work/spaces/shared_build_chats";
import { globalPagePath } from "@/desktop/shell/DesktopLayout/navbar/shell_modes";
import type { BuildThread } from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import { useWorkspaceStructuredSessionStore } from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspace_structured_session_store";

export const sharedBuildChatsAPI = createSharedBuildChatsApi(apiRequest);

/** Route path for viewing a read-only Build chat shared with the current user. */
export function sharedBuildChatPath(sessionId: string): string {
  return `${globalPagePath("workbench")}?sharedChat=${encodeURIComponent(sessionId)}`;
}

/** Extracts the shared Build chat session ID from a Build route, if present. */
export function sharedBuildChatRouteId(route: string | undefined): string | undefined {
  if (!route) return undefined;
  const qIndex = route.indexOf("?");
  if (qIndex < 0) return undefined;
  const query = route.slice(qIndex + 1).split("#")[0] ?? "";
  const params = new URLSearchParams(query);
  const id = params.get("sharedChat")?.trim();
  return id || undefined;
}

export interface SharedBuildChatSessionData {
  chat: SharedBuildChatSummary;
  turns: SharedBuildChatTurn[];
  change: number;
  hasMore: boolean;
}

interface SharedBuildChatsState {
  sharedWithMe: SharedBuildChatSummary[];
  loaded: boolean;
  problem: string;
  shareBySession: Record<string, BuildChatShareState>;
  turnsBySession: Record<string, SharedBuildChatSessionData>;
  revokedSessions: Record<string, boolean>;
  sessionProblems: Record<string, string>;
}

const emptyState: SharedBuildChatsState = {
  sharedWithMe: [],
  loaded: false,
  problem: "",
  shareBySession: {},
  turnsBySession: {},
  revokedSessions: {},
  sessionProblems: {},
};

export const useSharedBuildChatsStore = create<SharedBuildChatsState>(() => emptyState);

let generation = 0;

accountResets.listen(() => {
  generation += 1;
  useSharedBuildChatsStore.setState(emptyState);
});

useSpacesStore.subscribe?.(({ spaces }, before) => {
  if (spaces === before.spaces) return;
  const active = new Set(spaces.map((s) => s.id));
  useSharedBuildChatsStore.setState((prev) => {
    const nextTurns = { ...prev.turnsBySession };
    const nextRevoked = { ...prev.revokedSessions };
    let changed = false;
    for (const [sid, session] of Object.entries(prev.turnsBySession)) {
      if (session.chat.space_id && !active.has(session.chat.space_id)) {
        delete nextTurns[sid];
        nextRevoked[sid] = true;
        changed = true;
      }
    }
    const nextList = prev.sharedWithMe.filter(
      (item) => !item.space_id || active.has(item.space_id),
    );
    if (!changed && nextList.length === prev.sharedWithMe.length) return prev;
    return {
      ...prev,
      sharedWithMe: nextList,
      turnsBySession: nextTurns,
      revokedSessions: nextRevoked,
    };
  });
});

const statusOfError = (error: unknown) => (error as { status?: number } | null)?.status ?? 0;

const newestChange = (turns: readonly SharedBuildChatTurn[], from = 0) =>
  turns.reduce((max, item) => Math.max(max, item.change), from);

export async function loadSharedBuildChats(): Promise<void> {
  const asked = generation;
  try {
    const chats = await sharedBuildChatsAPI.listSharedWithMe();
    if (asked !== generation) return;
    useSharedBuildChatsStore.setState({
      sharedWithMe: chats,
      loaded: true,
      problem: "",
    });
  } catch (error) {
    if (asked !== generation) return;
    // Older servers without shared-build-chats return 404; treat as none.
    if (statusOfError(error) === 404) {
      useSharedBuildChatsStore.setState({ sharedWithMe: [], loaded: true, problem: "" });
      return;
    }
    useSharedBuildChatsStore.setState({
      loaded: true,
      problem: errorText(error),
    });
  }
}

export async function loadBuildChatShareState(
  sessionId: string,
): Promise<BuildChatShareState | null> {
  if (!sessionId) return null;
  const asked = generation;
  try {
    const state = await sharedBuildChatsAPI.getShare(sessionId);
    if (asked !== generation) return null;
    useSharedBuildChatsStore.setState((prev) => ({
      shareBySession: { ...prev.shareBySession, [sessionId]: state },
    }));
    return state;
  } catch (error) {
    if (asked !== generation) return null;
    if (statusOfError(error) === 404) {
      const notShared: BuildChatShareState = {
        session_id: sessionId,
        shared: false,
        viewers: [],
      };
      useSharedBuildChatsStore.setState((prev) => ({
        shareBySession: { ...prev.shareBySession, [sessionId]: notShared },
      }));
      return notShared;
    }
    throw error;
  }
}

/**
 * Ensures the owner's Build session row and all existing local turns are uploaded to the server
 * before sharing so viewers immediately see earlier messages (cleaned by the server).
 */
export async function ensureBuildChatUploadedForShare(
  account: string,
  thread: Pick<BuildThread, "id" | "title" | "engine" | "checkoutPath" | "deviceId">,
  deviceId: string | null,
): Promise<void> {
  const effectiveDevice = thread.deviceId || deviceId || "desktop";
  const engineId = thread.engine || "claude";
  const title = thread.title?.trim() || "Build chat";

  // Collect in-memory turns (if currently loaded) so unsaved turns flush before sharing.
  const liveRuns = useWorkspaceStructuredSessionStore.getState().sessions[thread.id]?.runs ?? [];
  let localTurns: ConversationTurn[] = liveRuns.map((run) => ({
    run: run.run,
    events: run.events,
    nextSeq: run.nextSeq,
    status: run.status,
  }));

  if (savedConversations.available() && account && account !== "local") {
    if (!localTurns.length) {
      try {
        const page = await savedConversations.page(account, thread.id);
        localTurns = page.turns;
      } catch {
        // Proceed with whatever turns are already synced on the server.
      }
    }
    if (localTurns.length > 0) {
      try {
        await savedConversations.save(
          account,
          {
            id: thread.id,
            workspaceId: thread.id,
            engineId,
            title,
            folder: thread.checkoutPath || "",
          },
          localTurns,
        );
      } catch {
        // Fall through to direct upload fallback if needed.
      }
    }
    await flushConversationUploadsNow().catch(() => undefined);
  }

  // Ensure the owner_agent_sessions row itself exists on the server even if the thread had 0 turns yet.
  try {
    await saveConversation(
      apiRequest,
      thread.id,
      {
        workspace_id: thread.id,
        device_id: effectiveDevice,
        engine_id: engineId,
        title,
        status: "idle",
      },
      0,
    );
  } catch {
    // Expected 409 conflict if the session already exists on the server.
  }

  // If running outside Tauri (web/test) and we have in-memory turns, upload them directly.
  if (!savedConversations.available() && localTurns.length > 0) {
    try {
      await putTurns(
        apiRequest,
        thread.id,
        localTurns.map((turn) => ({
          id: turn.run.id,
          state: turn.status,
          startedAt: turnStartedAt(turn),
          document: JSON.stringify(compactTurn(turn)),
        })),
      );
    } catch {
      // Ignore if turns already exist or server rejected stale batch.
    }
  }
}

/** Saves who may read a chat and who may work in it. `host` is the computer it runs on, left out for this one. */
export async function saveBuildChatShareState(
  sessionId: string,
  spaceId: string,
  people: readonly SharedBuildChatChoice[],
  host?: string | null,
): Promise<BuildChatShareState> {
  const inMachine = useSharedBuildChatsStore.getState().shareBySession[sessionId]?.in_machine;
  const updated = await saveChatShare(
    sharedBuildChatsAPI,
    { id: sessionId, host, inMachine },
    spaceId,
    people,
  );
  useSharedBuildChatsStore.setState((prev) => ({
    shareBySession: { ...prev.shareBySession, [sessionId]: updated },
  }));
  return updated;
}

/** Asks someone the chat is shared with to carry on with it in their own copy, or takes that back. */
export async function handOverBuildChat(
  sessionId: string,
  userId: string,
  on: boolean,
): Promise<BuildChatShareState> {
  const updated = await sharedBuildChatsAPI.handOver(sessionId, userId, on);
  useSharedBuildChatsStore.setState((prev) => ({
    shareBySession: { ...prev.shareBySession, [sessionId]: updated },
  }));
  return updated;
}

export const stopBuildChatShare = (sessionId: string, host?: string | null) =>
  saveBuildChatShareState(sessionId, "", [], host);

export async function loadSharedBuildChatTurns(sessionId: string): Promise<void> {
  if (!sessionId) return;
  const asked = generation;
  const existing = useSharedBuildChatsStore.getState().turnsBySession[sessionId];
  try {
    if (!existing) {
      const page = await sharedBuildChatsAPI.turns(sessionId);
      if (asked !== generation) return;
      const merged = mergeSharedBuildTurns([], page.turns);
      useSharedBuildChatsStore.setState((prev) => ({
        turnsBySession: {
          ...prev.turnsBySession,
          [sessionId]: {
            chat: page.chat,
            turns: merged,
            change: newestChange(merged),
            hasMore: page.hasMore,
          },
        },
        revokedSessions: { ...prev.revokedSessions, [sessionId]: false },
        sessionProblems: { ...prev.sessionProblems, [sessionId]: "" },
      }));
      return;
    }

    let change = existing.change;
    let latestChat = existing.chat;
    const fresh: SharedBuildChatTurn[] = [];
    for (;;) {
      const page = await sharedBuildChatsAPI.turns(sessionId, { after: change });
      if (asked !== generation) return;
      latestChat = page.chat;
      fresh.push(...page.turns);
      const last = newestChange(page.turns, change);
      if (!page.hasMore || last === change) break;
      change = last;
    }
    useSharedBuildChatsStore.setState((prev) => {
      const now = prev.turnsBySession[sessionId];
      if (!now) return prev;
      const turns = fresh.length ? mergeSharedBuildTurns(now.turns, fresh) : now.turns;
      return {
        turnsBySession: {
          ...prev.turnsBySession,
          [sessionId]: {
            ...now,
            chat: latestChat,
            turns,
            change: newestChange(fresh, now.change),
          },
        },
        revokedSessions: { ...prev.revokedSessions, [sessionId]: false },
        sessionProblems: { ...prev.sessionProblems, [sessionId]: "" },
      };
    });
  } catch (error) {
    if (asked !== generation) return;
    const status = statusOfError(error);
    if (status === 404 || status === 403) {
      useSharedBuildChatsStore.setState((prev) => {
        const nextTurns = { ...prev.turnsBySession };
        delete nextTurns[sessionId];
        return {
          sharedWithMe: prev.sharedWithMe.filter((item) => item.session_id !== sessionId),
          turnsBySession: nextTurns,
          revokedSessions: { ...prev.revokedSessions, [sessionId]: true },
          sessionProblems: { ...prev.sessionProblems, [sessionId]: "" },
        };
      });
      return;
    }
    useSharedBuildChatsStore.setState((prev) => ({
      sessionProblems: { ...prev.sessionProblems, [sessionId]: errorText(error) },
    }));
  }
}

export async function loadOlderSharedBuildChatTurns(sessionId: string): Promise<void> {
  const existing = useSharedBuildChatsStore.getState().turnsBySession[sessionId];
  const first = existing?.turns[0];
  if (!existing || !first) return;
  const page = await sharedBuildChatsAPI.turns(sessionId, { before: first.id });
  useSharedBuildChatsStore.setState((prev) => {
    const now = prev.turnsBySession[sessionId];
    if (!now) return prev;
    return {
      turnsBySession: {
        ...prev.turnsBySession,
        [sessionId]: {
          ...now,
          chat: page.chat,
          turns: mergeSharedBuildTurns(now.turns, page.turns),
          hasMore: page.hasMore,
        },
      },
    };
  });
}

/** Keeps the "Shared with me" list in Build sidebar live via `shared_build_chat` account events. */
export function useSharedBuildChats(account: string, enabled: boolean) {
  const chats = useSharedBuildChatsStore((state) => state.sharedWithMe);
  const loaded = useSharedBuildChatsStore((state) => state.loaded);

  useEffect(() => {
    if (!enabled || !account || account === "local") return;
    void loadSharedBuildChats();
    return subscribeAccountEvents(account, (event) => {
      if (event.topic === "reset" || event.topic === sharedBuildChatTopic) {
        void loadSharedBuildChats();
      }
    });
  }, [account, enabled]);

  return { chats, loaded };
}

/** Keeps the owner's share status banner for one Build thread live. */
export function useBuildChatShareState(
  account: string,
  sessionId: string,
  enabled: boolean,
): BuildChatShareState | undefined {
  const state = useSharedBuildChatsStore((s) => s.shareBySession[sessionId]);

  useEffect(() => {
    if (!enabled || !sessionId || !account || account === "local") return;
    void loadBuildChatShareState(sessionId).catch(() => undefined);
    return subscribeAccountEvents(account, (event) => {
      if (
        event.topic === "reset" ||
        (event.topic === sharedBuildChatTopic && (!event.id || event.id === sessionId))
      ) {
        void loadBuildChatShareState(sessionId).catch(() => undefined);
      }
    });
  }, [account, enabled, sessionId]);

  return state;
}

/** Follows one read-only shared Build chat live, handling incremental turns and instant revocation. */
export function useOpenSharedBuildChat(account: string, sessionId: string) {
  const data = useSharedBuildChatsStore((state) => state.turnsBySession[sessionId]);
  const revoked = useSharedBuildChatsStore((state) => Boolean(state.revokedSessions[sessionId]));
  const problem = useSharedBuildChatsStore((state) => state.sessionProblems[sessionId] ?? "");

  useEffect(() => {
    if (!sessionId || !account || account === "local") return;
    void loadSharedBuildChatTurns(sessionId);
    return subscribeAccountEvents(account, (event) => {
      if (
        event.topic === "reset" ||
        (event.topic === sharedBuildChatTopic && (!event.id || event.id === sessionId))
      ) {
        void loadSharedBuildChatTurns(sessionId);
        void loadSharedBuildChats();
      }
    });
  }, [account, sessionId]);

  return {
    data,
    revoked,
    problem,
    reload: () => void loadSharedBuildChatTurns(sessionId),
    loadOlder: () => loadOlderSharedBuildChatTurns(sessionId),
  };
}
