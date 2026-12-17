import { createContext, useContext } from "react";
import { create, useStore } from "zustand";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";

interface ChatSidePanelState {
  threadRootId: string;
  threadRoot: SpaceMessage | undefined;
  pinnedOpen: boolean;
  openThread(rootId: string, root?: SpaceMessage): void;
  closeThread(): void;
  openPinned(): void;
  closePinned(): void;
  reset(): void;
}

export const createChatSidePanel = () =>
  create<ChatSidePanelState>((set) => ({
    threadRootId: "",
    threadRoot: undefined,
    pinnedOpen: false,
    openThread: (threadRootId, threadRoot) => set({ threadRootId, threadRoot, pinnedOpen: false }),
    closeThread: () => set({ threadRootId: "", threadRoot: undefined }),
    openPinned: () =>
      set({
        pinnedOpen: true,
        threadRootId: "",
        threadRoot: undefined,
      }),
    closePinned: () => set({ pinnedOpen: false }),
    reset: () =>
      set({
        threadRootId: "",
        threadRoot: undefined,
        pinnedOpen: false,
      }),
  }));

export const useChatSidePanel = createChatSidePanel();
export const ChatPanelContext = createContext(useChatSidePanel);

export function useScopedChatPanel<T>(select: (panel: ChatSidePanelState) => T) {
  return useStore(useContext(ChatPanelContext), select);
}
