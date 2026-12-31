import { createContext, useContext } from "react";
import { create, useStore } from "zustand";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";

interface ChatSidePanelState {
  threadRootId: string;
  threadRoot: SpaceMessage | undefined;
  threadsListOpen: boolean;
  pinnedOpen: boolean;
  searchOpen: boolean;
  searchTab: "messages" | "shared";
  profileUserId: string;
  profileFallbackName: string;
  openThread(rootId: string, root?: SpaceMessage): void;
  closeThread(): void;
  openThreadsList(): void;
  closeThreadsList(): void;
  openPinned(): void;
  closePinned(): void;
  openSearch(tab?: "messages" | "shared"): void;
  closeSearch(): void;
  openProfile(userId: string, fallbackName?: string): void;
  closeProfile(): void;
  reset(): void;
}

export const createChatSidePanel = () =>
  create<ChatSidePanelState>((set) => ({
    threadRootId: "",
    threadRoot: undefined,
    threadsListOpen: false,
    pinnedOpen: false,
    searchOpen: false,
    searchTab: "messages",
    profileUserId: "",
    profileFallbackName: "",
    openThread: (threadRootId, threadRoot) =>
      set({
        threadRootId,
        threadRoot,
        threadsListOpen: false,
        pinnedOpen: false,
        searchOpen: false,
        profileUserId: "",
        profileFallbackName: "",
      }),
    closeThread: () => set({ threadRootId: "", threadRoot: undefined }),
    openThreadsList: () =>
      set({
        threadsListOpen: true,
        threadRootId: "",
        threadRoot: undefined,
        pinnedOpen: false,
        searchOpen: false,
        profileUserId: "",
        profileFallbackName: "",
      }),
    closeThreadsList: () => set({ threadsListOpen: false }),
    openPinned: () =>
      set({
        pinnedOpen: true,
        threadsListOpen: false,
        searchOpen: false,
        threadRootId: "",
        threadRoot: undefined,
        profileUserId: "",
        profileFallbackName: "",
      }),
    closePinned: () => set({ pinnedOpen: false }),
    openSearch: (searchTab = "messages") =>
      set({
        searchOpen: true,
        searchTab,
        pinnedOpen: false,
        threadsListOpen: false,
        threadRootId: "",
        threadRoot: undefined,
        profileUserId: "",
        profileFallbackName: "",
      }),
    closeSearch: () => set({ searchOpen: false }),
    openProfile: (profileUserId, profileFallbackName = "") =>
      set({
        profileUserId,
        profileFallbackName,
        threadsListOpen: false,
        pinnedOpen: false,
        searchOpen: false,
        threadRootId: "",
        threadRoot: undefined,
      }),
    closeProfile: () => set({ profileUserId: "", profileFallbackName: "" }),
    reset: () =>
      set({
        threadRootId: "",
        threadRoot: undefined,
        threadsListOpen: false,
        pinnedOpen: false,
        searchOpen: false,
        profileUserId: "",
        profileFallbackName: "",
      }),
  }));

export const useChatSidePanel = createChatSidePanel();
export const ChatPanelContext = createContext(useChatSidePanel);

export function useScopedChatPanel<T>(select: (panel: ChatSidePanelState) => T) {
  return useStore(useContext(ChatPanelContext), select);
}
