import { create } from "zustand";
import { createPort } from "@/shared/lib/seams";
import { invoke } from "@/native/invoke";
import { isDraftChat } from "@/features/agents/shared-folders/chat_folder";

export type ChatBranchMode = "direct" | "worktree";

export interface ChatBranch {
  project_id: string;
  branch: string;
  mode: ChatBranchMode;
  folder: string;
}

export interface BranchChoice {
  projectId: string;
  branch: string;
  mode: ChatBranchMode;
  existing: boolean;
}

interface ChatBranches {
  byConversation: Record<string, ChatBranch | null>;
  draft: BranchChoice | null;
  load(conversationId: string): Promise<void>;
  choose(conversationId: string, choice: BranchChoice): Promise<void>;
  adoptDraft(conversationId: string): Promise<void>;
  reset(): void;
}

function start(conversationId: string, choice: BranchChoice) {
  return invoke<ChatBranch>("project_chat_start", {
    projectId: choice.projectId,
    conversation: conversationId,
    branch: choice.branch,
    mode: choice.mode,
    existing: choice.existing,
  });
}

export const useChatBranches = create<ChatBranches>((set, get) => ({
  byConversation: {},
  draft: null,
  async load(conversationId) {
    if (isDraftChat(conversationId)) return;
    const found = await invoke<ChatBranch | null>("project_chat_branch", {
      conversation: conversationId,
    });
    set((state) => ({ byConversation: { ...state.byConversation, [conversationId]: found } }));
  },
  async choose(conversationId, choice) {
    if (isDraftChat(conversationId)) {
      set({ draft: choice });
      return;
    }
    const found = await start(conversationId, choice);
    set((state) => ({ byConversation: { ...state.byConversation, [conversationId]: found } }));
  },
  async adoptDraft(conversationId) {
    const { draft } = get();
    if (!draft || isDraftChat(conversationId)) return;
    set({ draft: null });
    const found = await start(conversationId, draft);
    set((state) => ({ byConversation: { ...state.byConversation, [conversationId]: found } }));
  },
  reset: () => set({ byConversation: {}, draft: null }),
}));

export function chatBranchOf(
  conversationId: string | null | undefined,
): ChatBranch | BranchChoice | null | undefined {
  if (!conversationId) return undefined;
  const state = useChatBranches.getState();
  if (isDraftChat(conversationId)) return state.draft;
  return state.byConversation[conversationId];
}

export const spaceServerOnline = createPort<() => boolean>(
  "whether the Space's server is connected",
);

export const projectNames = createPort<(spaceId: string, projectId: string) => Promise<string>>(
  "the name of a Space's Project",
);

const alwaysOnline = () => true;

export function useSpaceServerOnline(): boolean {
  return (spaceServerOnline.maybe() ?? alwaysOnline)();
}
