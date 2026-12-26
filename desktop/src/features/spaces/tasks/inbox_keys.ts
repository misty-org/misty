import type { KeyPress } from "@/shared/hooks/use_unfocused_keys";
import { inboxActions } from "./inbox_actions";
import type { TaskPageActions } from "./use_task_page_actions";
import type { TasksPageState } from "./use_tasks_page_state";

/** The keys that work in the inbox. */
export const inboxKeys = (s: TasksPageState, a: TaskPageActions) => (event: KeyPress) => {
  const inbox = inboxActions(s, a);
  const { current } = inbox;
  if (event.metaKey || event.ctrlKey) return false;
  if (event.altKey) {
    if (event.code !== "KeyU") return false;
    inbox.readAll();
    return true;
  }
  if (event.key === "Backspace") {
    if (event.shiftKey) inbox.clear(false);
    else if (current) inbox.remove(current);
    return true;
  }
  if (event.shiftKey) {
    const taskId = current?.task?.id;
    if (event.key.toLowerCase() === "v") {
      s.setDisplayOpen(true);
      return true;
    }
    if (event.key.toLowerCase() !== "s" || !taskId) return false;
    void s.work.follow(taskId, !s.work.subscriptions.includes(taskId));
    return true;
  }
  switch (event.key) {
    case "j":
    case "ArrowDown":
      inbox.step(1);
      return true;
    case "k":
    case "ArrowUp":
      inbox.step(-1);
      return true;
    case "u":
      if (current) inbox.toggleRead(current);
      return true;
    case "h":
      if (current) s.setSnoozing(true);
      return true;
    case "f":
      if (s.work.inbox.length) s.setFilterOpen(true);
      return true;
    case "Escape":
      if (!current) return false;
      inbox.pick(undefined);
      return true;
    default:
      return false;
  }
};
