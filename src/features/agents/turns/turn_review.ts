import { createContext } from "react";
import type { DiffInput, TurnReviewFile } from "@misty/ui";
import { parseEditArgs } from "@/features/agents/progress/payload/edit_line_stats";
import type { Item } from "./turn_item_types";
import type { ChangedFile } from "./turn_items";

export const TurnReviewOwner = createContext<
  | {
      account: string;
      spaceId: string;
      personal: boolean;
      conversationId: string;
    }
  | undefined
>(undefined);

export const ReviewDraftContext = createContext<((comment: string) => void) | undefined>(undefined);

function capturedPatch(path: string, diff: string): DiffInput {
  // Some engines omit file headers from their per-file patches.
  const safePath = path.replace(/[\r\n\t]/g, " ");
  return {
    path,
    patch: diff.startsWith("@@ ") ? `--- a/${safePath}\n+++ b/${safePath}\n${diff}` : diff,
  };
}

// Use the turn's recorded payload only. A file may since have changed, moved,
// or only be available on the user's other machine.
export function turnReviewFiles(
  files: readonly ChangedFile[],
  items: readonly Item[],
): TurnReviewFile[] {
  const captured = new Map(files.map((file) => [file.path, [] as DiffInput[]]));
  for (const item of items) {
    if (item.status !== "completed") continue;
    if (item.type === "file_change") {
      const details = item.changes.length ? item.changes : [{ path: item.path, diff: item.diff }];
      for (const change of details) {
        const diff = change.diff || item.diff;
        if (diff) captured.get(change.path)?.push(capturedPatch(change.path, diff));
      }
      continue;
    }
    if (item.type !== "tool" || !["Edit", "Write", "MultiEdit", "NotebookEdit"].includes(item.name))
      continue;
    const input = item.input as {
      file_path?: unknown;
      notebook_path?: unknown;
      edits?: unknown;
    } | null;
    const path = input?.file_path ?? input?.notebook_path;
    if (typeof path !== "string" || !path) continue;
    const changes = captured.get(path);
    if (!changes) continue;
    const edits = Array.isArray(input?.edits) ? input.edits : [input];
    for (const edit of edits) {
      const args = parseEditArgs(edit);
      if (!args) continue;
      if (args.patch) changes.push(capturedPatch(path, args.patch));
      else if (args.oldString !== undefined || args.newString !== undefined) {
        changes.push({ path, before: args.oldString ?? "", after: args.newString ?? "" });
      } else if (args.content !== undefined)
        changes.push({ path, before: null, after: args.content });
    }
  }
  return files.map((file) => ({ ...file, changes: captured.get(file.path) ?? [] }));
}
