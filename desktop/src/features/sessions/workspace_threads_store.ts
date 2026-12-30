import { create } from "zustand";

/** The thread the server has for each conversation, so sending one again keeps it. */
export const useWorkspaceThreadsStore = create<{ threadBySession: Record<string, string> }>(() => ({
  threadBySession: {},
}));
