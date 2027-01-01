import { create } from "zustand";

/** What a chat's Changes should show next: one file of its folder, or all of them. */
interface AskedChanges {
  path: string | null;
}

/** Asked for outside the Changes pane, which takes it once it is open and has read the folder. */
export const useAskedChanges = create<{
  byChat: Record<string, AskedChanges>;
  ask(chat: string, path: string | null): void;
  shown(chat: string): void;
}>((set) => ({
  byChat: {},
  ask: (chat, path) => set((state) => ({ byChat: { ...state.byChat, [chat]: { path } } })),
  shown: (chat) =>
    set((state) => {
      const { [chat]: _shown, ...byChat } = state.byChat;
      return { byChat };
    }),
}));
