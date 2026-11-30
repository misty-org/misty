export type TaskKeyAction =
  "next" | "previous" | "open" | "close" | "new" | "status" | "priority" | "assignee" | "labels";

const keys: Record<string, TaskKeyAction> = {
  j: "next",
  ArrowDown: "next",
  k: "previous",
  ArrowUp: "previous",
  Enter: "open",
  Escape: "close",
  c: "new",
  s: "status",
  p: "priority",
  a: "assignee",
  l: "labels",
};

export function taskKeyAction(event: React.KeyboardEvent): TaskKeyAction | null {
  if (event.metaKey || event.ctrlKey || event.altKey || event.defaultPrevented) return null;
  const target = event.target as HTMLElement;
  if (
    target.closest(
      "input, textarea, select, [contenteditable='true'], [role='menu'], [role='dialog'], [role='listbox']",
    )
  )
    return null;
  if (event.key === "Enter" && target.closest("button, a")) return null;
  return keys[event.key] ?? null;
}
