import type { PRLineNote, PullRequestThread } from "@misty-ui/shared/review";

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

export function matchingThread<Thread extends PullRequestThread>(
  threads: readonly Thread[],
  note: PRLineNote,
) {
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

/** The comments on a file's lines after one of their threads changed. */
export function withThread(
  notes: readonly PRLineNote[],
  thread: PullRequestThread,
  cursor: string | null,
) {
  const replacement = buildInlineReviewComments(thread, cursor);
  return notes.flatMap((note) =>
    note.threadId !== thread.id ? [note] : note.threadCursor !== undefined ? replacement : [],
  );
}
