import type { DiffInput, TurnReviewFile } from "@misty-ui/shared/diff-input";
import { parseEditArgs } from "../progress/editLineStats";
import { editsFiles, pathOf } from "../progress/toolWords";
import type { Item } from "./turnItemTypes";
import type { ChangedFile } from "./turnItems";

/** Lines of a patch as a diff of their file. */
export function capturedPatch(path: string, diff: string): DiffInput {
  // Some engines omit file headers from their per-file patches.
  const safePath = path.replace(/[\r\n\t]/g, " ");
  return {
    path,
    patch: diff.startsWith("@@ ") ? `--- a/${safePath}\n+++ b/${safePath}\n${diff}` : diff,
  };
}

/** What an edit tool's arguments say it changed in a file. */
function editChanges(path: string, input: unknown): DiffInput[] {
  const { edits } = (input ?? {}) as { edits?: unknown };
  return (Array.isArray(edits) ? edits : [input]).flatMap((edit): DiffInput[] => {
    const args = parseEditArgs(edit);
    if (!args) return [];
    if (args.patch) return [capturedPatch(path, args.patch)];
    if (args.oldString !== undefined || args.newString !== undefined)
      return [{ path, before: args.oldString ?? "", after: args.newString ?? "" }];
    return args.content === undefined ? [] : [{ path, before: null, after: args.content }];
  });
}

/** What one step changed, for a row that opens to it. */
export function stepChanges(args: unknown): DiffInput[] {
  const { changes } = (args ?? {}) as { changes?: unknown };
  if (Array.isArray(changes))
    return (changes as { path: string; diff?: string | null }[]).flatMap((change) =>
      change.diff ? [capturedPatch(change.path, change.diff)] : [],
    );
  const edited = pathOf(args);
  return edited ? editChanges(edited, args) : [];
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
    if (item.type !== "tool" || item.server || !editsFiles(item.name)) continue;
    const path = pathOf(item.input);
    if (path) captured.get(path)?.push(...editChanges(path, item.input));
  }
  return files.map((file) => ({ ...file, changes: captured.get(file.path) ?? [] }));
}
