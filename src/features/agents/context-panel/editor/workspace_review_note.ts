// From Orca editor/markdown-source-tools/monaco/monaco-markdown-selection-annotation,
// lib/editor/markdown/review-notes/markdown-review-notes, diff-comment-compat and
// shared/file-review/diff-comments-format. MIT, Copyright (c) 2026 Lovecast Inc.
import type { EditorState } from "@codemirror/state";
import { sanitizeLinkedPrompt } from "@/shared/lib/prompt_links";
import { getContextualCopyLineRange } from "./workspace_selection_copy";

export interface ReviewTarget {
  path: string;
  lines: string;
  source: "selection" | "line";
  quote: string;
  unsaved: boolean;
}

export function captureReviewTarget(
  state: EditorState,
  path: string,
  unsaved: boolean,
): ReviewTarget {
  const { doc, selection } = state;
  if (selection.ranges.length !== 1) throw Error("Select one range or place the cursor on a line.");
  if (/[\r\n\t\u2028\u2029]/u.test(path) || sanitizeLinkedPrompt(path).hiddenCharacters)
    throw Error("This file name contains hidden characters. Choose a different file.");
  const { from, to, empty } = selection.main;
  const start = doc.lineAt(from);
  const end = doc.lineAt(to);
  // An editor's full-line selection ends at column one of the next line.
  const { startLine, endLine } = getContextualCopyLineRange({
    startLineNumber: start.number,
    endLineNumber: end.number,
    endColumn: to - end.from + 1,
  });
  return {
    path,
    lines: startLine !== endLine ? "Lines " + startLine + "-" + endLine : "Line " + endLine,
    source: empty ? "line" : "selection",
    quote: (empty ? start.text : doc.sliceString(from, to)).trim(),
    unsaved,
  };
}

function escapeMarkdownReviewNoteBody(body: string): string {
  return body
    .replace(/\\/g, "\\\\")
    .replace(/"/g, '\\"')
    .replace(/\r/g, "\\r")
    .replace(/\n/g, "\\n");
}

export function formatReviewNote(target: ReviewTarget, note: string, include: boolean) {
  const excerpt = include ? target.quote.replace(/\r\n?|\n|[\u2028\u2029]/gu, "\n> ") : "";
  return [
    "File: " + target.path,
    target.unsaved ? "Source: unsaved editor text" : "Source: workspace file",
    "",
    target.lines,
    ...(excerpt ? ["Excerpt:\n> " + excerpt] : []),
    'User comment: "' + escapeMarkdownReviewNoteBody(note.trim()) + '"',
  ].join("\n");
}
