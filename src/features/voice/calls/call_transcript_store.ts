import { create } from "zustand";
import type { CallTranscriptLine } from "./call_transcript_actions";

export const CALL_TRANSCRIPT_LINE_EVENT = "misty:call-transcript-line";

export interface CallTranscriptEventDetail {
  callKey: string;
  line: CallTranscriptLine;
}

const MAX_LINES_PER_CALL = 500;

interface CallTranscriptState {
  open: boolean;
  linesByCall: Record<string, CallTranscriptLine[]>;
  setOpen(open: boolean): void;
  toggleOpen(): void;
  appendLine(callKey: string, line: CallTranscriptLine): void;
  clearCall(callKey: string): void;
}

export const useCallTranscriptStore = create<CallTranscriptState>((set) => ({
  open: false,
  linesByCall: {},
  setOpen: (open) => set({ open }),
  toggleOpen: () => set((state) => ({ open: !state.open })),
  appendLine: (callKey, line) =>
    set((state) => {
      const prev = state.linesByCall[callKey] ?? [];
      if (prev.some((item) => item.id === line.id)) return state;
      const next = [...prev, line].slice(-MAX_LINES_PER_CALL);
      return {
        linesByCall: {
          ...state.linesByCall,
          [callKey]: next,
        },
      };
    }),
  clearCall: (callKey) =>
    set((state) => {
      if (!(callKey in state.linesByCall)) return state;
      const next = { ...state.linesByCall };
      delete next[callKey];
      return { linesByCall: next };
    }),
}));

export function publishCallTranscriptLine(callKey: string, line: CallTranscriptLine): void {
  if (typeof window === "undefined") return;
  window.dispatchEvent(
    new CustomEvent<CallTranscriptEventDetail>(CALL_TRANSCRIPT_LINE_EVENT, {
      detail: { callKey, line },
    }),
  );
}

export function subscribeCallTranscriptLines(
  callKey: string,
  listener: (line: CallTranscriptLine) => void,
): () => void {
  if (typeof window === "undefined") return () => undefined;
  const handler = (raw: Event) => {
    const detail = (raw as CustomEvent<CallTranscriptEventDetail>).detail;
    if (!detail || detail.callKey !== callKey) return;
    listener(detail.line);
  };
  window.addEventListener(CALL_TRANSCRIPT_LINE_EVENT, handler);
  return () => window.removeEventListener(CALL_TRANSCRIPT_LINE_EVENT, handler);
}
