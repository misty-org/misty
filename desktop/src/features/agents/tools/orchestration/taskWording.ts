// How tasks and saved requests read in the answers agents get.
import { firstMarkdownPlainLine } from "@shared/lib/markdownPlainLine";

const oneLine = (text: string | undefined) => (text ?? "").replace(/\s+/g, " ").trim();

/** One line of at most `max` characters, ending in `mark` when cut, never between a surrogate pair. */
function cutLine(text: string | undefined, max: number, mark: string): string {
  const line = oneLine(text);
  if (line.length <= max) return line;
  const cut = line.slice(0, max - mark.length).replace(/[\uD800-\uDBFF]$/, "");
  return cut.trimEnd() + mark;
}

export function taskNames(input: { spec: string; taskTitle?: string; displayName?: string }) {
  const title =
    cutLine(input.taskTitle, 80, "...") ||
    // The limit bounds the Markdown pass on one huge line; a heading's link fits well within it.
    cutLine(firstMarkdownPlainLine(input.spec, { lineLimit: 4_000 }) || input.spec, 80, "...");
  return { taskTitle: title, displayName: cutLine(input.displayName, 160, "...") || title };
}

const BRIEF = 160;
export const briefTasks = <T extends { spec: string }>(tasks: readonly T[]) =>
  tasks.map((task) => ({
    ...task,
    spec: cutLine(task.spec, BRIEF, "…"),
    // Whitespace cleanup alone must not trigger agents to refetch an already complete brief.
    spec_truncated: oneLine(task.spec).length > BRIEF,
  }));

export function requestStateText(
  requestId: string,
  state: "completed" | "pending" | "absent",
  method: string | undefined,
): string {
  if (state === "completed") {
    return `Request ${requestId} already took effect${method ? ` (${method})` : ""}. Replaying it with requestId ${requestId} returns the recorded outcome and starts nothing new.`;
  }
  if (state === "pending") {
    return `Request ${requestId} was accepted${method ? ` by ${method}` : ""} but its outcome is not recorded yet. The original mutation may still be running, or Misty may have restarted before recording its outcome. Wait for the original command when it is still running. Otherwise replay it with requestId ${requestId}. Do not issue a fresh mutation.`;
  }
  return `No receipt for request ${requestId} under this caller identity. It never reached this Misty runtime, failed before recording anything, or its receipt was pruned. Absent is not proof that nothing happened.`;
}
