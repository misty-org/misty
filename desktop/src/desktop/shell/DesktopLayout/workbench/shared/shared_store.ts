import { create } from "zustand";
import { accountResets } from "@/features/account";
import { useSpacesStore } from "@/features/spaces";
import { coalescedReload } from "@misty/work/realtime/coalesced_reload";
import { mergeTurns, type SharedChat, type SharedTurn } from "@misty/work/spaces/shared_workspaces";
import { errorText } from "@/shared/lib/format";
import { sharedWorkspacesAPI } from "./shared_api";

export interface ChatTurns {
  turns: SharedTurn[];
  /** The newest change of these turns that is known here. */
  change: number;
  hasOlder: boolean;
}

interface SharedState {
  /** By workspace. */
  chats: Record<string, SharedChat[]>;
  queue: Record<string, SharedTurn[]>;
  /** By chat. */
  turns: Record<string, ChatTurns>;
  /** Why something couldn't be read, by workspace or chat. */
  problems: Record<string, string>;
}

const nothing: SharedState = { chats: {}, queue: {}, turns: {}, problems: {} };

/**
 * What is in the shared workspaces that are open. It stays in memory only: it belongs to the Space, and nobody
 * keeps a copy after they leave.
 */
export const useSharedStore = create<SharedState>(() => nothing);

/** Goes up when what was asked for may not be kept anymore: another account, or a Space that was left. */
let generation = 0;

accountResets.listen(() => {
  generation += 1;
  useSharedStore.setState(nothing);
});

const without = <T>(record: Record<string, T>, ids: readonly string[]) =>
  Object.fromEntries(Object.entries(record).filter(([id]) => !ids.includes(id)));

/** Drops everything read from a workspace, once this person can't read it anymore. */
export function forgetSharedWorkspace(workspaceId: string) {
  useSharedStore.setState((state) => {
    const chats = (state.chats[workspaceId] ?? []).map((chat) => chat.id);
    return {
      chats: without(state.chats, [workspaceId]),
      queue: without(state.queue, [workspaceId]),
      turns: without(state.turns, chats),
      problems: without(state.problems, [workspaceId, ...chats]),
    };
  });
}

/** The Space of each workspace that was read, so leaving the Space drops what is known of it. */
const spaceOf = new Map<string, string>();

useSpacesStore.subscribe?.(({ spaces }, before) => {
  if (spaces === before.spaces) return;
  for (const [workspaceId, spaceId] of spaceOf)
    if (!spaces.some((space) => space.id === spaceId)) {
      generation += 1;
      spaceOf.delete(workspaceId);
      forgetSharedWorkspace(workspaceId);
    }
});

const noAccess = (error: unknown) =>
  [403, 404].includes((error as { status?: number } | null)?.status ?? 0);

/** Reads one thing, joining reads that are asked for at the same time, and keeps why it failed. */
function read(
  { spaceId, workspaceId, id = workspaceId }: { spaceId: string; workspaceId: string; id?: string },
  what: string,
  run: () => Promise<(state: SharedState) => Partial<SharedState>>,
) {
  return coalescedReload(`shared:${what}:${id}`, async () => {
    const asked = generation;
    try {
      const found = await run();
      if (asked !== generation) return;
      spaceOf.set(workspaceId, spaceId);
      useSharedStore.setState((state) => ({
        ...found(state),
        problems: without(state.problems, [id]),
      }));
    } catch (error) {
      if (asked !== generation) return;
      if (noAccess(error)) forgetSharedWorkspace(workspaceId);
      useSharedStore.setState((state) => ({
        problems: { ...state.problems, [id]: errorText(error) },
      }));
    }
  });
}

export const loadSharedChats = (spaceId: string, workspaceId: string) =>
  read({ spaceId, workspaceId }, "chats", async () => {
    const found = await sharedWorkspacesAPI.chats(spaceId, workspaceId);
    const chats = found.sort((a, b) => Date.parse(a.created_at) - Date.parse(b.created_at));
    return (state) => ({ chats: { ...state.chats, [workspaceId]: chats } });
  });

export const loadSharedQueue = (spaceId: string, workspaceId: string) =>
  read({ spaceId, workspaceId }, "queue", async () => {
    const queue = await sharedWorkspacesAPI.queue(spaceId, workspaceId);
    return (state) => ({ queue: { ...state.queue, [workspaceId]: queue } });
  });

const newest = (turns: readonly SharedTurn[], from = 0) =>
  turns.reduce((change, turn) => Math.max(change, turn.change), from);

/** Older messages come a page at a time, so one that changed further back waits for its own page. */
const reached = ({ turns: [first], hasOlder }: ChatTurns, fresh: readonly SharedTurn[]) =>
  hasOlder && first
    ? fresh.filter((turn) => Date.parse(turn.created_at) >= Date.parse(first.created_at))
    : fresh;

/** The newest messages of a chat at first, and after that only what changed since. */
export const loadSharedTurns = (spaceId: string, workspaceId: string, chatId: string) =>
  read({ spaceId, workspaceId, id: chatId }, "turns", async () => {
    const known = useSharedStore.getState().turns[chatId];
    if (!known) {
      const page = await sharedWorkspacesAPI.turns(spaceId, workspaceId, chatId);
      const first: ChatTurns = {
        turns: mergeTurns([], page.turns),
        change: newest(page.turns),
        hasOlder: page.hasMore,
      };
      return (state) => ({ turns: { ...state.turns, [chatId]: first } });
    }
    let { change } = known;
    const fresh: SharedTurn[] = [];
    for (;;) {
      const page = await sharedWorkspacesAPI.turns(spaceId, workspaceId, chatId, {
        after_change: change,
      });
      fresh.push(...page.turns);
      const last = newest(page.turns, change);
      if (!page.hasMore || last === change) break;
      change = last;
    }
    return (state) => {
      const now = state.turns[chatId];
      if (!now || !fresh.length) return {};
      const turns = mergeTurns(now.turns, reached(now, fresh));
      return {
        turns: { ...state.turns, [chatId]: { ...now, turns, change: newest(fresh, now.change) } },
      };
    };
  });

export async function loadOlderTurns(spaceId: string, workspaceId: string, chatId: string) {
  const first = useSharedStore.getState().turns[chatId]?.turns[0];
  if (!first) return;
  const page = await sharedWorkspacesAPI.turns(spaceId, workspaceId, chatId, { before: first.id });
  useSharedStore.setState((state) => {
    const now = state.turns[chatId];
    if (!now) return state;
    return {
      turns: {
        ...state.turns,
        [chatId]: { ...now, turns: mergeTurns(now.turns, page.turns), hasOlder: page.hasMore },
      },
    };
  });
}

/** Puts a chat in place right away, once the server has it. */
export function keepSharedChat(workspaceId: string, chat: SharedChat) {
  useSharedStore.setState((state) => {
    const known = (state.chats[workspaceId] ?? []).filter((item) => item.id !== chat.id);
    return { chats: { ...state.chats, [workspaceId]: [...known, chat] } };
  });
}

/** One turn of a workspace by its id, whichever chat it is in, if it was read. */
export function knownTurn(state: SharedState, workspaceId: string, turnId: string) {
  const isIt = (turn: SharedTurn) => turn.id === turnId;
  for (const chat of state.chats[workspaceId] ?? []) {
    const turn = state.turns[chat.id]?.turns.find(isIt);
    if (turn) return turn;
  }
  return state.queue[workspaceId]?.find(isIt);
}

/** Puts one turn in place right away, such as a message that was just sent. */
export function keepSharedTurn(workspaceId: string, turn: SharedTurn) {
  useSharedStore.setState((state) => {
    const waits = turn.state === "queued" || turn.state === "running";
    const queue = (state.queue[workspaceId] ?? []).filter((item) => item.id !== turn.id);
    const known = state.turns[turn.chat_id];
    return {
      queue: { ...state.queue, [workspaceId]: waits ? [...queue, turn] : queue },
      ...(known
        ? {
            turns: {
              ...state.turns,
              [turn.chat_id]: { ...known, turns: mergeTurns(known.turns, [turn]) },
            },
          }
        : {}),
    };
  });
}

/** Puts the queue in a new order right away. The running turn stays in front. */
export function keepQueueOrder(workspaceId: string, order: readonly string[]) {
  useSharedStore.setState((state) => {
    const place = (turn: SharedTurn) => {
      if (turn.state === "running") return -1;
      const at = order.indexOf(turn.id);
      return at < 0 ? order.length : at;
    };
    const queue = [...(state.queue[workspaceId] ?? [])].sort((a, b) => place(a) - place(b));
    return { queue: { ...state.queue, [workspaceId]: queue } };
  });
}
