import type { WorkspaceChange } from "@misty-ui/desktop";

export type Take = "left" | "right" | "both";

/** One part of the text after another, on lines of their own. */
const after = (first: string, second: string) =>
  first && second && !first.endsWith("\n") ? `${first}\n${second}` : first + second;

/**
 * The text with one side, or both, taken for each change. What isn't part of a change is the same
 * in both files. Every change without an answer keeps the left.
 */
export function mergeText(
  right: string,
  changes: readonly WorkspaceChange[],
  takes: readonly (Take | undefined)[],
): string {
  let text = "";
  let at = 0;
  changes.forEach((change, index) => {
    const theirs = right.slice(change.from, change.to);
    const take = takes[index] ?? "left";
    text += right.slice(at, change.from);
    text +=
      take === "left"
        ? change.original
        : take === "right"
          ? theirs
          : after(change.original, theirs);
    at = change.to;
  });
  return text + right.slice(at);
}
