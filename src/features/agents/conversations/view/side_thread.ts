import { create } from "zustand";

export type SideThread =
  | {
      kind: "helper";
      conversationId: string;
      messageId: string;
      runId?: string;
      helperId: string;
    }
  | { kind: "thread"; conversationId: string; threadId: string };

interface SideThreadState {
  open: SideThread | null;
  show(thread: SideThread): void;
  close(): void;
}

export const useSideThread = create<SideThreadState>((set) => ({
  open: null,
  show: (open) => set({ open }),
  close: () => set({ open: null }),
}));

export function sideThreadKey(thread: SideThread | null) {
  if (!thread) return "";
  return thread.kind === "helper"
    ? `helper:${thread.messageId}:${thread.helperId}`
    : `thread:${thread.threadId}`;
}
