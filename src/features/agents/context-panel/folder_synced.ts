import { create } from "zustand";

export const useFolderSynced = create<{ rounds: Record<string, number> }>(() => ({ rounds: {} }));

export function folderSynced(conversationId: string) {
  useFolderSynced.setState((state) => ({
    rounds: { ...state.rounds, [conversationId]: (state.rounds[conversationId] ?? 0) + 1 },
  }));
}

export const useFolderRound = (conversationId: string) =>
  useFolderSynced((state) => state.rounds[conversationId] ?? 0);
