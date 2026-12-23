import { createContext, type RefObject } from "react";
import { create } from "zustand";

// A pane can share both a thread and message IDs with a second split.
// Never resolve a task's parent against an unrelated transcript.
export const TaskParentContext = createContext<{
  scope: string;
  conversationId: string;
  transcript: RefObject<HTMLDivElement | null>;
  /** Set where the tasks cover the chat instead of sitting in the side panel. */
  closeTasks?(): void;
} | null>(null);

export interface OpenHelper {
  frame?: string;
  conversationId: string;
  messageId: string;
  runId?: string;
  helperId: string;
}

interface OpenHelperState {
  open: OpenHelper | null;
  alternate?: boolean;
  show(helper: OpenHelper, alternate?: boolean): void;
  close(): void;
}

export const useOpenHelper = create<OpenHelperState>((set) => ({
  open: null,
  show: (open, alternate) => set({ open, alternate }),
  close: () => set({ open: null, alternate: undefined }),
}));
