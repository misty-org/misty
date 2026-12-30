import { create } from "zustand";

interface ChatFindState {
  key: string;
  seed: string;
  request: number;
  open(key: string, seed?: string): void;
  close(): void;
}

export const useChatFindStore = create<ChatFindState>((set) => ({
  key: "",
  seed: "",
  request: 0,
  open: (key, seed = "") => set((state) => ({ key, seed, request: state.request + 1 })),
  close: () => set({ key: "", seed: "" }),
}));

export const spaceChatFindKey = (spaceId: string, conversationId: string) =>
  `space-chat:${spaceId}:${conversationId}`;

export const buildThreadFindKey = (threadId: string) => `build-thread:${threadId}`;

export const workspaceSessionFindKey = (workspaceId: string, conversationId: string) =>
  `workspace-session:${workspaceId}:${conversationId}`;

export const sharedWorkspaceFindKey = (workspaceId: string, conversationId: string) =>
  `shared-workspace:${workspaceId}:${conversationId}`;

export const botChatFindKey = (botId: string, chatId: string) => `bot-chat:${botId}:${chatId}`;
