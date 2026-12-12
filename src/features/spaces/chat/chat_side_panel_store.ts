import { create } from "zustand";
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

export const useChatSidePanel = create<ChatSidePanelState>((set) => ({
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
