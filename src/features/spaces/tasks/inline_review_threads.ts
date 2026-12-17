// Adapted from Orca 298e0587, pull-request-page/files/inline-comments.ts,
// shared/github/comments/pr-inline-comment-placement.ts and pull-request-page/conversation/reply.ts.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import { useCallback, useState } from "react";
import type { PRLineNote, PullRequestThread } from "@misty/ui";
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

export function buildInlineReviewComments(
  thread: PullRequestThread,
  cursor: string | null,
): PRLineNote[] {
  const { line, path, start } = thread;
  // Never use a stale originalLine on a current patch. Misty also renders
  // the removed side, so preserve that side explicitly for a LEFT thread.
  if (
    thread.outdated ||
    !path ||
    !line ||
    !Number.isSafeInteger(line) ||
    line < 1 ||
    (start != null && (!Number.isSafeInteger(start) || start < 1 || start > line))
  )
    return [];
  return thread.comments.map((comment, index) => ({
    id: comment.id ?? thread.id + "-" + index,
    body: comment.body,
    author: comment.author,
    line,
    startLine: start ?? undefined,
    path,
    left: !!thread.left,
    resolved: thread.resolved,
    threadId: thread.id,
    // Only the real root comment offers thread actions. A synthesized ID,
    // a newly posted single note, or a private note never becomes a target.
    ...(index === 0 && comment.id && thread.id ? { threadCursor: cursor } : {}),
  }));
}

export function matchingThread(threads: readonly PullRequestThread[], note: PRLineNote) {
  const matches = threads.filter((row) => row.id === note.threadId);
  const row = matches[0];
  if (
    matches.length !== 1 ||
    !row ||
    !note.threadId ||
    note.threadCursor === undefined ||
    row.outdated ||
    row.path !== note.path ||
    row.line !== note.line ||
    (row.start ?? undefined) !== note.startLine ||
    !!row.left !== note.left ||
    row.comments[0]?.id !== note.id
  )
    throw Error("This thread moved or changed. Reload the inline review comments.");
  return row;
}
