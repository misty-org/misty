import { useCallback, useState } from "react";
import type { PRLineNote, PullRequestThread } from "@misty-ui/desktop";
import {
  isAPISessionTransitioning,
  readAPISessionGeneration,
  readAPIAccountId,
} from "@/api/client/session";
import { currentProfile, spaceWindow } from "@/features/app-windows";

export function reviewThreadOwner() {
  return JSON.stringify([
    readAPIAccountId(),
    readAPISessionGeneration(),
    currentProfile().id,
    spaceWindow().spaceId,
  ]);
}

// Keep unsent replies across Overview ↔ Files. A late acknowledgement clears
// only the exact draft which was submitted in that revision and profile.
export function useThreadDrafts(revision: string) {
  const [entries, setEntries] = useState<Record<string, Record<string, string>>>({});
  const [owner] = useState(reviewThreadOwner);
  const key = JSON.stringify([owner, revision]);
  const current = useCallback(
    () => owner === reviewThreadOwner() && !isAPISessionTransitioning(),
    [owner],
  );
  return {
    current,
    drafts: current() ? (entries[key] ?? {}) : {},
    onDraft(id: string, text: string, expected?: string) {
      if (!current()) return;
      setEntries((previous) => {
        if (expected !== undefined && previous[key]?.[id] !== expected) return previous;
        return { ...previous, [key]: { ...previous[key], [id]: text } };
      });
    },
  };
}
export type ThreadDrafts = ReturnType<typeof useThreadDrafts>;
export interface FocusedThread {
  note: PRLineNote;
  verify(): Promise<void>;
  onChanged(thread: PullRequestThread): void;
  onClose(): void;
}
