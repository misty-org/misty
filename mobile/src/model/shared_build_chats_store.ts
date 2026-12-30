import {
  createSharedBuildChatsApi,
  mergeSharedBuildTurns,
  saveChatShare,
  type BuildChatShareState,
  type SharedBuildChatChoice,
  type SharedBuildChatSummary,
  type SharedBuildChatTurn,
} from "@misty/work/spaces/shared_build_chats";
import { create } from "zustand";
import { isOnScreen, onScreen } from "./on_screen";
import { ownerServer } from "./owner_server";
import { reasonOf } from "./reason";
import { ServerError } from "./server";
import { useSharedBuildWork } from "./shared_build_work";

const api = createSharedBuildChatsApi(ownerServer);

export type SharedBuildChatSession = {
  chat: SharedBuildChatSummary;
  turns: SharedBuildChatTurn[];
  change: number;
  hasMore: boolean;
};

type SharedBuildChatsState = {
  sharedWithMe: SharedBuildChatSummary[];
  loaded: boolean;
  problem?: string;
  shareBySession: Record<string, BuildChatShareState>;
  turnsBySession: Record<string, SharedBuildChatSession>;
  revoked: Record<string, boolean>;
  sessionProblems: Record<string, string>;
  loadList: () => Promise<void>;
  loadShare: (sessionId: string) => Promise<BuildChatShareState>;
  /** `host` is the computer the chat runs on. Nobody left ends the sharing. */
  setShare: (
    sessionId: string,
    host: string,
    spaceId: string,
    people: readonly SharedBuildChatChoice[],
  ) => Promise<BuildChatShareState>;
  /** Asks someone it is shared with to carry on with it in their own copy, or takes that back. */
  handOver: (sessionId: string, userId: string, on: boolean) => Promise<BuildChatShareState>;
  loadTurns: (sessionId: string) => Promise<void>;
  loadOlder: (sessionId: string) => Promise<void>;
  forgetSpace: (spaceId: string) => void;
  reset: () => void;
};

const newestChange = (turns: readonly SharedBuildChatTurn[], from = 0) =>
  turns.reduce((max, item) => Math.max(max, item.change), from);

const initialState = {
  sharedWithMe: [] as SharedBuildChatSummary[],
  loaded: false,
  problem: undefined as string | undefined,
  shareBySession: {} as Record<string, BuildChatShareState>,
  turnsBySession: {} as Record<string, SharedBuildChatSession>,
  revoked: {} as Record<string, boolean>,
  sessionProblems: {} as Record<string, string>,
};

/** Build chats shared with or by this user. Kept in memory only so revocation clears immediately. */
export const useSharedBuildChats = create<SharedBuildChatsState>((set, get) => ({
  ...initialState,
  loadList: async () => {
    try {
      const chats = await api.listSharedWithMe();
      set({ sharedWithMe: chats, loaded: true, problem: undefined });
    } catch (reason) {
      const status = reason instanceof ServerError ? reason.status : 0;
      if (status === 404) {
        set({ sharedWithMe: [], loaded: true, problem: undefined });
        return;
      }
      set({ loaded: true, problem: reasonOf(reason) });
    }
  },
  loadShare: async (sessionId) => {
    try {
      const state = await api.getShare(sessionId);
      set((prev) => ({ shareBySession: { ...prev.shareBySession, [sessionId]: state } }));
      return state;
    } catch (reason) {
      const status = reason instanceof ServerError ? reason.status : 0;
      if (status === 404) {
        const empty: BuildChatShareState = { session_id: sessionId, shared: false, viewers: [] };
        set((prev) => ({ shareBySession: { ...prev.shareBySession, [sessionId]: empty } }));
        return empty;
      }
      throw reason;
    }
  },
  setShare: async (sessionId, host, spaceId, people) => {
    const inMachine = get().shareBySession[sessionId]?.in_machine;
    const updated = await saveChatShare(api, { id: sessionId, host, inMachine }, spaceId, people);
    set((prev) => ({ shareBySession: { ...prev.shareBySession, [sessionId]: updated } }));
    return updated;
  },
  handOver: async (sessionId, userId, on) => {
    const updated = await api.handOver(sessionId, userId, on);
    set((prev) => ({ shareBySession: { ...prev.shareBySession, [sessionId]: updated } }));
    return updated;
  },
  loadTurns: async (sessionId) => {
    const existing = get().turnsBySession[sessionId];
    try {
      if (!existing) {
        const page = await api.turns(sessionId);
        const merged = mergeSharedBuildTurns([], page.turns);
        set((prev) => ({
          turnsBySession: {
            ...prev.turnsBySession,
            [sessionId]: {
              chat: page.chat,
              turns: merged,
              change: newestChange(merged),
              hasMore: page.hasMore,
            },
          },
          revoked: { ...prev.revoked, [sessionId]: false },
          sessionProblems: { ...prev.sessionProblems, [sessionId]: "" },
        }));
        return;
      }
      let change = existing.change;
      let latestChat = existing.chat;
      const fresh: SharedBuildChatTurn[] = [];
      for (;;) {
        const page = await api.turns(sessionId, { after: change });
        latestChat = page.chat;
        fresh.push(...page.turns);
        const last = newestChange(page.turns, change);
        if (!page.hasMore || last === change) break;
        change = last;
      }
      set((prev) => {
        const now = prev.turnsBySession[sessionId];
        if (!now) return prev;
        return {
          turnsBySession: {
            ...prev.turnsBySession,
            [sessionId]: {
              ...now,
              chat: latestChat,
              turns: fresh.length ? mergeSharedBuildTurns(now.turns, fresh) : now.turns,
              change: newestChange(fresh, now.change),
            },
          },
          revoked: { ...prev.revoked, [sessionId]: false },
          sessionProblems: { ...prev.sessionProblems, [sessionId]: "" },
        };
      });
    } catch (reason) {
      const status = reason instanceof ServerError ? reason.status : 0;
      if (status === 404 || status === 403) {
        set((prev) => {
          const nextTurns = { ...prev.turnsBySession };
          delete nextTurns[sessionId];
          return {
            sharedWithMe: prev.sharedWithMe.filter((item) => item.session_id !== sessionId),
            turnsBySession: nextTurns,
            revoked: { ...prev.revoked, [sessionId]: true },
            sessionProblems: { ...prev.sessionProblems, [sessionId]: "" },
          };
        });
        return;
      }
      set((prev) => ({
        sessionProblems: { ...prev.sessionProblems, [sessionId]: reasonOf(reason) },
      }));
    }
  },
  loadOlder: async (sessionId) => {
    const existing = get().turnsBySession[sessionId];
    const first = existing?.turns[0];
    if (!existing || !first) return;
    const page = await api.turns(sessionId, { before: first.id });
    set((prev) => {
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
  },
  forgetSpace: (spaceId) =>
    set((prev) => {
      const nextTurns = { ...prev.turnsBySession };
      const nextRevoked = { ...prev.revoked };
      for (const [sid, session] of Object.entries(prev.turnsBySession)) {
        if (session.chat.space_id === spaceId) {
          delete nextTurns[sid];
          nextRevoked[sid] = true;
        }
      }
      return {
        sharedWithMe: prev.sharedWithMe.filter((item) => item.space_id !== spaceId),
        turnsBySession: nextTurns,
        revoked: nextRevoked,
      };
    }),
  reset: () => {
    useSharedBuildWork.getState().reset();
    set(initialState);
  },
}));

/** Reloads shared-with-me list and any open shared Build chat screen (e.g. after reconnect). */
export async function reloadSharedBuildChats() {
  const { loadList, loadTurns } = useSharedBuildChats.getState();
  await loadList();
  const openIds = onScreen("shared build chat");
  await Promise.all(openIds.map((id) => loadTurns(id)));
}

/** Handles live `shared_build_chat` account events for viewers and owners. */
export function takeSharedBuildChatEvent(
  sessionId: string,
  soon: (key: string, ms: number, run: () => Promise<unknown>) => void,
) {
  const { loadList, loadShare, loadTurns, shareBySession } = useSharedBuildChats.getState();
  soon("shared-build-chats:list", 250, () => loadList());
  if (sessionId && isOnScreen(`shared build chat:${sessionId}`)) {
    soon(`shared-build-chat:turns:${sessionId}`, 250, () => loadTurns(sessionId));
  }
  if (sessionId && (shareBySession[sessionId] || isOnScreen(`conversation:${sessionId}`))) {
    soon(`shared-build-chat:share:${sessionId}`, 250, () => loadShare(sessionId));
  }
  takeSharedBuildHereEvent(sessionId, soon);
}

/** Someone came, left, is typing or did something in a shared chat that is open here. */
export function takeSharedBuildHereEvent(
  sessionId: string,
  soon: (key: string, ms: number, run: () => Promise<unknown>) => void,
) {
  if (!sessionId || !useSharedBuildWork.getState().bySession[sessionId]) return;
  if (!isOnScreen(`shared build chat:${sessionId}`) && !isOnScreen(`conversation:${sessionId}`)) return;
  soon(`shared-build-chat:here:${sessionId}`, 150, () => useSharedBuildWork.getState().load(sessionId));
}
