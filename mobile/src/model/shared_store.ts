import { hostRemoteTurnAnswer } from "@misty/work/host/host_requests";
import type { RequestAnswer } from "@misty/work/host/host_types";
import {
  createSharedWorkspacesApi,
  type SharedChat,
  type SharedTurn,
  type SharedWorkspace,
} from "@misty/work/spaces/shared_workspaces";
import { create } from "zustand";
import { currentUserId } from "./chat_store";
import { isOnScreen, onScreen } from "./on_screen";
import { ownerServer } from "./owner_server";
import { reasonOf } from "./reason";
import { ServerError } from "./server";
import { chatTitle, newestChange, queueInOrder, withFresh, type ChatTurns } from "./shared_turns";
import { useStore } from "./store";
import { newId } from "./turn_events";

const sharedApi = createSharedWorkspacesApi(ownerServer);

/** The host engine session name a shared turn runs in (matches `turn_session` in `misty-agents`). */
export const sharedTurnSession = (turnId: string) => `shared-turn-${turnId}`;

type Change = Parameters<typeof sharedApi.change>[2];

type SharedState = {
  /** The shared workspaces of each Space, archived ones too. */
  bySpace: Record<string, SharedWorkspace[]>;
  /** By workspace. */
  chats: Record<string, SharedChat[]>;
  queue: Record<string, SharedTurn[]>;
  /** By chat. */
  turns: Record<string, ChatTurns>;
  /** Why something couldn't be read, by Space, workspace or chat. */
  problems: Record<string, string>;
  load: (spaceId: string) => Promise<void>;
  loadChats: (spaceId: string, workspaceId: string) => Promise<void>;
  loadQueue: (spaceId: string, workspaceId: string) => Promise<void>;
  /** The newest messages of a chat at first, and after that only what changed since. */
  loadTurns: (spaceId: string, workspaceId: string, chatId: string) => Promise<void>;
  loadOlder: (spaceId: string, workspaceId: string, chatId: string) => Promise<void>;
  /** Sends a message, in a chat that starts with it when `chatId` is left out. Answers the chat it is in. */
  ask: (workspace: SharedWorkspace, chatId: string | undefined, text: string) => Promise<string>;
  /** Puts the messages that wait in another order. */
  order: (workspace: SharedWorkspace, turnIds: readonly string[]) => Promise<void>;
  /** Stops a turn, or takes it out of the queue. */
  cancel: (workspace: SharedWorkspace, turnId: string) => Promise<void>;
  change: (workspace: SharedWorkspace, change: Change) => Promise<void>;
  /** Picks the computer this person's messages run on. The other steps are done there. */
  pickComputer: (workspace: SharedWorkspace, deviceId: string) => Promise<void>;
  leave: (workspace: SharedWorkspace) => Promise<void>;
  /** Answers a pending approval or question on the sender's own running turn. */
  answerTurn: (workspace: SharedWorkspace, turn: SharedTurn, requestId: string, answer: RequestAnswer) => Promise<void>;
  /** Drops all cached shared workspace data for a Space the person left or deleted. */
  forgetSpace: (spaceId: string) => void;
};

const without = <T>(record: Record<string, T>, ids: readonly string[]) => Object.fromEntries(Object.entries(record).filter(([id]) => !ids.includes(id)));

/** What is in shared workspaces. It stays in memory only: it belongs to the Space, and nobody keeps a copy after they leave. */
export const useShared = create<SharedState>((set, get) => {
  /** Reads one thing and keeps why it failed. What this person may not read anymore is dropped. */
  const read = async (id: string, workspaceId: string | undefined, ask: () => Promise<(state: SharedState) => Partial<SharedState>>) => {
    try {
      const found = await ask();
      set((state) => ({ ...found(state), problems: without(state.problems, [id]) }));
    } catch (reason) {
      const status = reason instanceof ServerError ? reason.status : 0;
      if (workspaceId && (status === 403 || status === 404)) forget(workspaceId);
      // A server from before shared workspaces has none, which is no failure.
      else if (status === 404) return set((state) => ({ bySpace: { ...state.bySpace, [id]: [] }, problems: without(state.problems, [id]) }));
      set((state) => ({ problems: { ...state.problems, [id]: reasonOf(reason) } }));
    }
  };
  const forget = (workspaceId: string) =>
    set((state) => {
      const chats = (state.chats[workspaceId] ?? []).map((chat) => chat.id);
      return { chats: without(state.chats, [workspaceId]), queue: without(state.queue, [workspaceId]), turns: without(state.turns, chats) };
    });
  const putWorkspace = (saved: SharedWorkspace) =>
    set(({ bySpace }) => {
      const known = bySpace[saved.space_id] ?? [];
      const next = known.some((item) => item.id === saved.id) ? known.map((item) => (item.id === saved.id ? saved : item)) : [...known, saved];
      return { bySpace: { ...bySpace, [saved.space_id]: next } };
    });
  return {
    bySpace: {},
    chats: {},
    queue: {},
    turns: {},
    problems: {},
    load: (spaceId) =>
      read(spaceId, undefined, async () => {
        const found = await sharedApi.list(spaceId);
        return (state) => ({ bySpace: { ...state.bySpace, [spaceId]: found } });
      }),
    loadChats: (spaceId, workspaceId) =>
      read(workspaceId, workspaceId, async () => {
        const found = (await sharedApi.chats(spaceId, workspaceId)).sort((a, b) => Date.parse(b.created_at) - Date.parse(a.created_at));
        return (state) => ({ chats: { ...state.chats, [workspaceId]: found } });
      }),
    loadQueue: (spaceId, workspaceId) =>
      read(workspaceId, workspaceId, async () => {
        const found = await sharedApi.queue(spaceId, workspaceId);
        return (state) => ({ queue: { ...state.queue, [workspaceId]: found } });
      }),
    loadTurns: (spaceId, workspaceId, chatId) =>
      read(chatId, workspaceId, async () => {
        const known = get().turns[chatId];
        if (!known) {
          const page = await sharedApi.turns(spaceId, workspaceId, chatId);
          return (state) => ({ turns: { ...state.turns, [chatId]: withFresh({ turns: [], change: 0, hasOlder: page.hasMore }, page.turns) } });
        }
        let { change } = known;
        const fresh: SharedTurn[] = [];
        for (;;) {
          const page = await sharedApi.turns(spaceId, workspaceId, chatId, { after_change: change });
          fresh.push(...page.turns);
          const last = newestChange(page.turns, change);
          if (!page.hasMore || last === change) break;
          change = last;
        }
        return (state) => {
          const now = state.turns[chatId];
          return now && fresh.length ? { turns: { ...state.turns, [chatId]: withFresh(now, fresh) } } : {};
        };
      }),
    loadOlder: async (spaceId, workspaceId, chatId) => {
      const first = get().turns[chatId]?.turns[0];
      if (!first) return;
      const page = await sharedApi.turns(spaceId, workspaceId, chatId, { before: first.id });
      set((state) => {
        const now = state.turns[chatId];
        return now ? { turns: { ...state.turns, [chatId]: { ...withFresh({ ...now, hasOlder: false }, page.turns), change: now.change, hasOlder: page.hasMore } } } : {};
      });
    },
    ask: async (workspace, chatId, text) => {
      const { id, space_id: spaceId, engine_id } = workspace;
      try {
        let to = chatId;
        if (!to) {
          to = newId();
          const title = chatTitle(text);
          await sharedApi.startChat(spaceId, id, { id: to, title });
          const chat: SharedChat = { id: to, title, created_by: currentUserId(), created_at: new Date().toISOString() };
          set((state) => ({ chats: { ...state.chats, [id]: [chat, ...(state.chats[id] ?? []).filter((item) => item.id !== chat.id)] } }));
        }
        const turn = await sharedApi.ask(spaceId, id, { id: newId(), chat_id: to, text, engine_id });
        set((state) => {
          const known = state.turns[turn.chat_id];
          return {
            queue: { ...state.queue, [id]: [...(state.queue[id] ?? []).filter((item) => item.id !== turn.id), turn] },
            // The change isn't taken over, so nothing that changed before it is passed by.
            ...(known ? { turns: { ...state.turns, [turn.chat_id]: { ...withFresh(known, [turn]), change: known.change } } } : {}),
          };
        });
        return to;
      } catch (reason) {
        // The steps or the agent changed meanwhile. The list then says what is left to do.
        if (reason instanceof ServerError && reason.code === "not_ready") {
          void get().load(spaceId);
          throw new Error("Your computer isn’t ready for this workspace. Finish the steps there first.");
        }
        throw reason;
      }
    },
    order: async ({ id, space_id: spaceId }, turnIds) => {
      set((state) => ({ queue: { ...state.queue, [id]: queueInOrder(state.queue[id] ?? [], turnIds) } }));
      try {
        await sharedApi.order(spaceId, id, turnIds);
      } catch (reason) {
        void get().loadQueue(spaceId, id);
        throw reason;
      }
    },
    cancel: async ({ id, space_id: spaceId }, turnId) => {
      await sharedApi.cancel(spaceId, id, turnId);
      await get().loadQueue(spaceId, id);
    },
    change: async ({ id, space_id: spaceId }, change) => putWorkspace(await sharedApi.change(spaceId, id, change)),
    pickComputer: async ({ id, space_id: spaceId }, device_id) =>
      putWorkspace(await sharedApi.join(spaceId, id, { device_id, project_ready: false, setup_version: 0, agent_ready: false })),
    leave: async ({ id, space_id: spaceId }) => {
      await sharedApi.leave(spaceId, id);
      await get().load(spaceId);
    },
    answerTurn: async (workspace, turn, requestId, answer) => {
      if (turn.user_id !== currentUserId()) {
        throw new Error("Only the person who sent this message can answer what the agent asks.");
      }
      const computer = useStore.getState().computers.find((item) => item.id === turn.device_id);
      if (!computer?.online) {
        throw new Error(`${computer?.name ?? "Your computer"} is asleep or offline. Nothing was sent.`);
      }
      // "Always" would outlive the shared workspace, so scope it to this turn just like desktop does.
      const scoped: RequestAnswer =
        answer.kind === "approval" && answer.answer.decision === "allow_always"
          ? { kind: "approval", answer: { decision: "allow_thread" } }
          : answer;
      await hostRemoteTurnAnswer(turn.device_id, {
        session: sharedTurnSession(turn.id),
        request_id: requestId,
        answer: scoped,
      });
      await Promise.all([
        get().loadTurns(workspace.space_id, workspace.id, turn.chat_id),
        get().loadQueue(workspace.space_id, workspace.id),
      ]);
    },
    forgetSpace: (spaceId) =>
      set((state) => {
        const workspaces = state.bySpace[spaceId] ?? [];
        const workspaceIds = workspaces.map((item) => item.id);
        const chatIds = workspaceIds.flatMap((id) => (state.chats[id] ?? []).map((chat) => chat.id));
        return {
          bySpace: without(state.bySpace, [spaceId]),
          chats: without(state.chats, workspaceIds),
          queue: without(state.queue, workspaceIds),
          turns: without(state.turns, chatIds),
          problems: without(state.problems, [spaceId, ...workspaceIds, ...chatIds]),
        };
      }),
  };
});

/** Reads again what was read before and what is open. */
export async function reloadShared() {
  const { bySpace, load, loadChats, loadQueue, loadTurns } = useShared.getState();
  await Promise.all(Object.keys(bySpace).map(load));
  const open = Object.values(useShared.getState().bySpace)
    .flat()
    .filter((item) => isOnScreen(`shared workspace:${item.id}`));
  await Promise.all(
    open.flatMap(({ id, space_id: spaceId }) => [
      loadChats(spaceId, id),
      loadQueue(spaceId, id),
      ...(useShared.getState().chats[id] ?? []).filter((chat) => onScreen("shared chat").includes(chat.id)).map((chat) => loadTurns(spaceId, id, chat.id)),
    ]),
  );
}

/** Follows a change of a shared workspace, for what was read of it. */
export function takeSharedEvent(
  spaceId: string,
  { workspaceId, chatId, turnId }: { workspaceId: string; chatId: string; turnId: string },
  soon: (key: string, ms: number, run: () => Promise<unknown>) => void,
) {
  const { bySpace, load, loadChats, loadQueue, loadTurns } = useShared.getState();
  // A working agent reports every second, and that rarely changes the list.
  if (bySpace[spaceId]) soon(`shared list:${spaceId}:${turnId ? "turn" : ""}`, turnId ? 5000 : 200, () => load(spaceId));
  if (!workspaceId || !isOnScreen(`shared workspace:${workspaceId}`)) return;
  soon(`shared queue:${workspaceId}`, 300, () => loadQueue(spaceId, workspaceId));
  if (!turnId) soon(`shared chats:${workspaceId}`, 300, () => loadChats(spaceId, workspaceId));
  for (const id of onScreen("shared chat")) if (!chatId || chatId === id) soon(`shared turns:${id}`, 300, () => loadTurns(spaceId, workspaceId, id));
}
