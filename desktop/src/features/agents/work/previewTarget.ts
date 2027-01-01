import { create } from "zustand";

export interface PreviewTarget {
  scope: string;
  workspace: string;
  view: string;
  root: string;
  open(terminalId: string, origin: string): void;
}

// Only a focused workspace with a verified checkout can receive a preview.
// A stale inspector must match this exact handle again after its async reads.
export const usePreviewTarget = create<{ target?: PreviewTarget }>(() => ({}));
