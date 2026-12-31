import { create } from "zustand";
import { notify } from "@misty-ui/desktop";
import { accountResets } from "@/features/account";
import { useSpacesStore } from "@/features/spaces";
import { errorText } from "@/shared/lib/format";
import { coalescedReload } from "@misty/work/realtime/coalescedReload";
import type { SharedTurnReaction } from "@misty/work/spaces/sharedWorkspaces";
import { sharedWorkspacesAPI } from "./sharedApi";

/** How long a teammate's typing indicator remains visible without another heartbeat. */
export const SHARED_TYPING_TTL_MS = 6_000;

export interface SharedReplyTarget {
  turnId: string;
  authorName?: string;
  quote: string;
}

interface SharedCollabState {
  /** Reactions grouped by turn ID. Kept strictly in memory for the current Space session. */
  reactionsByTurn: Record<string, SharedTurnReaction[]>;
  /** Ephemeral typing expirations (epoch ms) keyed by `${workspaceId}:${chatId}` -> userId -> expiresAt. */
  typingByChat: Record<string, Record<string, number>>;
  /** Structured reply target keyed by `${workspaceId}:${chatId}`. */
  replyByChat: Record<string, SharedReplyTarget>;
}

const emptyState: SharedCollabState = {
  reactionsByTurn: {},
  typingByChat: {},
  replyByChat: {},
};

export const useSharedCollabStore = create<SharedCollabState>(() => emptyState);

export const sharedTypingKey = (workspaceId: string, chatId: string) => `${workspaceId}:${chatId}`;

let generation = 0;
const spaceOfWorkspace = new Map<string, string>();
const workspaceOfTurn = new Map<string, string>();

accountResets?.listen?.(() => {
  generation += 1;
  spaceOfWorkspace.clear();
  workspaceOfTurn.clear();
  useSharedCollabStore.setState(emptyState);
});

export function forgetSharedCollabWorkspace(workspaceId: string) {
  const dropTurns = new Set<string>();
  for (const [turnId, wsId] of workspaceOfTurn) {
    if (wsId === workspaceId) {
      dropTurns.add(turnId);
      workspaceOfTurn.delete(turnId);
    }
  }
  const prefix = `${workspaceId}:`;
  useSharedCollabStore.setState((state) => ({
    reactionsByTurn: Object.fromEntries(
      Object.entries(state.reactionsByTurn).filter(([turnId]) => !dropTurns.has(turnId)),
    ),
    typingByChat: Object.fromEntries(
      Object.entries(state.typingByChat).filter(([key]) => !key.startsWith(prefix)),
    ),
    replyByChat: Object.fromEntries(
      Object.entries(state.replyByChat).filter(([key]) => !key.startsWith(prefix)),
    ),
  }));
}

useSpacesStore.subscribe?.(({ spaces }, before) => {
  if (spaces === before.spaces) return;
  for (const [workspaceId, spaceId] of spaceOfWorkspace) {
    if (!spaces.some((space) => space.id === spaceId)) {
      generation += 1;
      spaceOfWorkspace.delete(workspaceId);
      forgetSharedCollabWorkspace(workspaceId);
    }
  }
});

function withViewerFlag(
  reactions: readonly SharedTurnReaction[],
  userId: string,
): SharedTurnReaction[] {
  return reactions.map((item) => ({
    ...item,
    reacted_by_me: item.user_ids.includes(userId),
  }));
}

function optimisticToggle(
  existing: readonly SharedTurnReaction[],
  emoji: string,
  userId: string,
): { next: SharedTurnReaction[]; removing: boolean } {
  const current = existing.find((item) => item.emoji === emoji);
  const removing = Boolean(current?.reacted_by_me || current?.user_ids.includes(userId));
  if (removing) {
    const next = existing
      .map((item) => {
        if (item.emoji !== emoji) return item;
        const userIds = item.user_ids.filter((id) => id !== userId);
        const count = Math.max(0, item.count - 1);
        return count > 0 ? { ...item, count, user_ids: userIds, reacted_by_me: false } : null;
      })
      .filter((item): item is SharedTurnReaction => item !== null);
    return { next, removing: true };
  }
  if (current) {
    return {
      removing: false,
      next: existing.map((item) =>
        item.emoji === emoji
          ? {
              ...item,
              count: item.count + 1,
              user_ids: item.user_ids.includes(userId) ? item.user_ids : [...item.user_ids, userId],
              reacted_by_me: true,
            }
          : item,
      ),
    };
  }
  return {
    removing: false,
    next: [...existing, { emoji, count: 1, user_ids: [userId], reacted_by_me: true }],
  };
}

/** Loads aggregated reactions for all turns of one shared chat (or workspace). */
export function loadSharedReactions(spaceId: string, workspaceId: string, chatId?: string) {
  if (typeof sharedWorkspacesAPI.reactions !== "function") return Promise.resolve();
  const key = `shared:reactions:${workspaceId}:${chatId ?? "*"}`;
  return coalescedReload(key, async () => {
    const asked = generation;
    try {
      const loaded = await sharedWorkspacesAPI.reactions(spaceId, workspaceId, chatId);
      if (asked !== generation) return;
      spaceOfWorkspace.set(workspaceId, spaceId);
      for (const turnId of Object.keys(loaded)) workspaceOfTurn.set(turnId, workspaceId);
      useSharedCollabStore.setState((state) => ({
        reactionsByTurn: { ...state.reactionsByTurn, ...loaded },
      }));
    } catch {
      // Older servers without reactions endpoints simply show none.
    }
  });
}

/** Optimistically toggles a reaction on a shared turn and syncs with the server. */
export async function toggleSharedReaction(
  spaceId: string,
  workspaceId: string,
  turnId: string,
  emoji: string,
  userId: string,
) {
  const previous = useSharedCollabStore.getState().reactionsByTurn[turnId] ?? [];
  const { next, removing } = optimisticToggle(previous, emoji, userId);
  spaceOfWorkspace.set(workspaceId, spaceId);
  workspaceOfTurn.set(turnId, workspaceId);
  useSharedCollabStore.setState((state) => ({
    reactionsByTurn: { ...state.reactionsByTurn, [turnId]: next },
  }));
  try {
    const result = removing
      ? await sharedWorkspacesAPI.removeReaction(spaceId, workspaceId, turnId, emoji)
      : await sharedWorkspacesAPI.addReaction(spaceId, workspaceId, turnId, emoji);
    useSharedCollabStore.setState((state) => ({
      reactionsByTurn: {
        ...state.reactionsByTurn,
        [turnId]: withViewerFlag(result.reactions, userId),
      },
    }));
  } catch (error) {
    useSharedCollabStore.setState((state) => ({
      reactionsByTurn: { ...state.reactionsByTurn, [turnId]: previous },
    }));
    notify({ tone: "error", message: errorText(error) });
  }
}

/** Applies a live `shared_workspace.reaction` Space event into memory. */
export function applySharedReactionEvent(
  spaceId: string,
  workspaceId: string,
  turnId: string,
  reactions: readonly SharedTurnReaction[] | undefined,
  viewerUserId: string,
  chatId?: string,
) {
  spaceOfWorkspace.set(workspaceId, spaceId);
  workspaceOfTurn.set(turnId, workspaceId);
  if (!reactions) {
    void loadSharedReactions(spaceId, workspaceId, chatId);
    return;
  }
  useSharedCollabStore.setState((state) => ({
    reactionsByTurn: {
      ...state.reactionsByTurn,
      [turnId]: withViewerFlag(reactions, viewerUserId),
    },
  }));
}

/** Applies an ephemeral `shared_workspace.typing` event, auto-expiring after 6 seconds. */
export function applySharedTypingEvent(
  spaceId: string,
  workspaceId: string,
  chatId: string,
  userId: string,
  active: boolean,
  viewerUserId: string,
) {
  if (!userId || userId === viewerUserId) return;
  spaceOfWorkspace.set(workspaceId, spaceId);
  const key = sharedTypingKey(workspaceId, chatId);
  useSharedCollabStore.setState((state) => {
    const current = state.typingByChat[key] ?? {};
    if (!active) {
      if (!(userId in current)) return state;
      const { [userId]: _removed, ...rest } = current;
      return {
        typingByChat: {
          ...state.typingByChat,
          [key]: rest,
        },
      };
    }
    return {
      typingByChat: {
        ...state.typingByChat,
        [key]: { ...current, [userId]: Date.now() + SHARED_TYPING_TTL_MS },
      },
    };
  });
}

export function setSharedReplyTarget(
  workspaceId: string,
  chatId: string,
  target: SharedReplyTarget | null,
) {
  const key = sharedTypingKey(workspaceId, chatId);
  useSharedCollabStore.setState((state) => {
    if (!target) {
      if (!(key in state.replyByChat)) return state;
      const { [key]: _removed, ...rest } = state.replyByChat;
      return { replyByChat: rest };
    }
    return { replyByChat: { ...state.replyByChat, [key]: target } };
  });
}

export function takeSharedReplyTarget(
  workspaceId: string,
  chatId: string,
): SharedReplyTarget | undefined {
  const key = sharedTypingKey(workspaceId, chatId);
  const current = useSharedCollabStore.getState().replyByChat[key];
  if (current) setSharedReplyTarget(workspaceId, chatId, null);
  return current;
}
