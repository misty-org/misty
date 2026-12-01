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
      "input, textarea, select, [contenteditable='true'], [role='menu'], [role='dialog'], [role='alertdialog'], [role='listbox']",
    )
  )
    return null;
  if (event.key === "Enter" && target.closest("button, a")) return null;
  return keys[event.key] ?? null;
}

export type TaskViewAction =
  | "status"
  | "priority"
  | "assignee"
  | "assign_me"
  | "labels"
  | "due"
  | "clear_due"
  | "project"
  | "rename"
  | "describe"
  | "comment"
  | "subtask"
  | "blocked_by"
  | "blocks"
  | "related"
  | "set_parent"
  | "link"
  | "parent_task"
  | "first_subtask"
  | "copy_key"
  | "copy_link"
  | "copy_title"
  | "copy_branch"
  | "copy_markdown"
  | "delete"
  | "next"
  | "previous"
  | "close";

const sequenceKeys: Record<string, TaskViewAction> = { b: "blocked_by", x: "blocks", r: "related" };
const plainViewKeys: Record<string, TaskViewAction> = {
  s: "status",
  p: "priority",
  a: "assignee",
  i: "assign_me",
  l: "labels",
  j: "next",
  k: "previous",
  Escape: "close",
};

function typing(target: HTMLElement) {
  return Boolean(
    target.closest(
      "input, textarea, select, [contenteditable='true'], [role='menu'], [role='dialog'], [role='alertdialog'], [role='listbox']",
    ),
  );
}

export function taskViewKey(
  event: React.KeyboardEvent,
  pending: { current: string | null },
): TaskViewAction | null {
  if (event.defaultPrevented) return null;
  const mod = event.metaKey || event.ctrlKey;
  const key = event.key;
  const lower = key.toLowerCase();
  if (mod && event.shiftKey) {
    if (key === "ArrowUp") return "parent_task";
    if (key === "ArrowDown") return "first_subtask";
    if (lower === "d") return "clear_due";
    if (lower === "m") return "project";
    if (lower === "o") return "subtask";
    if (lower === "p") return "set_parent";
    if (key === "." || key === ">") return "copy_branch";
    if (key === "'" || key === '"') return "copy_title";
    if (key === "," || key === "<") return "copy_link";
    if (lower === "i" && event.ctrlKey) return "describe";
    if (lower === "l" && event.ctrlKey) return null;
    return null;
  }
  if (mod && event.altKey && event.code === "KeyC") return "copy_markdown";
  if (mod && !event.altKey) {
    if (key === ".") return "copy_key";
    if (key === "Backspace") return "delete";
    if (event.ctrlKey && lower === "m") return "comment";
    if (event.ctrlKey && lower === "l") return "link";
    return null;
  }
  const target = event.target as HTMLElement;
  if (typing(target) || event.altKey) return null;
  if (pending.current === "m") {
    pending.current = null;
    return sequenceKeys[lower] ?? null;
  }
  if (event.shiftKey) {
    if (lower === "r") return "rename";
    if (lower === "d") return "due";
    return null;
  }
  if (lower === "m") {
    pending.current = "m";
    window.setTimeout(() => {
      if (pending.current === "m") pending.current = null;
    }, 2000);
    return null;
  }
  return plainViewKeys[key] ?? null;
}
