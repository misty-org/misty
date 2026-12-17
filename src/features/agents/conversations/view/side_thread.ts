import { createContext, type RefObject } from "react";
import { create } from "zustand";

// A pane can share both a thread and message IDs with a second split.
// Never resolve a task's parent against an unrelated transcript.
export const TaskParentContext = createContext<{
  scope: string;
  conversationId: string;
  transcript: RefObject<HTMLDivElement | null>;
} | null>(null);

export type SideThread =
  | {
      kind: "helper";
      frame?: string;
      conversationId: string;
      messageId: string;
      runId?: string;
      helperId: string;
    }
  | { kind: "draft"; conversationId: string; previousThreadId?: string; previousFrame?: string }
  | { kind: "thread"; conversationId: string; threadId: string; frame?: string };

interface SideThreadState {
  open: SideThread | null;
  alternate?: boolean;
  show(thread: SideThread, alternate?: boolean): void;
  close(): void;
}

export const useSideThread = create<SideThreadState>((set) => ({
  open: null,
  show: (open, alternate) => set({ open, alternate }),
  close: () => set({ open: null, alternate: undefined }),
}));

export function sideThreadKey(thread: SideThread | null) {
  if (!thread) return "";
  if (thread.kind === "draft") return `draft:${thread.conversationId}`;
  return thread.kind === "helper"
    ? `helper:${thread.messageId}:${thread.helperId}`
    : `thread:${thread.threadId}`;
}
