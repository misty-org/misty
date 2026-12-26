import { notify } from "@misty/ui";
import { inboxShown, inboxSnoozed } from "@misty/work/tasks/inbox_words";
import type { InboxItem } from "@misty/work/tasks/project_types";
import { tasksAPI } from "./tasks_api";
import type { TaskPageActions } from "./use_task_page_actions";
import type { TasksPageState } from "./use_tasks_page_state";

/** What the inbox lists, and what can be done with one of it or with all of it. */
export function inboxActions(s: TasksPageState, a: TaskPageActions) {
  const { work, place, inboxId, setInboxId, setFocusId, setFetched, findTask } = s;
  const items = inboxShown(work.inbox);
  const snoozed = inboxSnoozed(work.inbox);
  const listed = [...items, ...snoozed];
  const current = listed.find((item) => item.id === inboxId);
  const pick = (item: InboxItem | undefined) => {
    setInboxId(item?.id ?? null);
    const taskId = item?.task?.id;
    setFocusId(taskId ?? null);
    if (!item) return;
    if (!item.read_at) void work.updateInbox(item, { read: true });
    if (taskId && !findTask(taskId))
      void tasksAPI.task(place, taskId).then(
        ({ task }) => setFetched((known) => ({ ...known, [task.id]: task })),
        () => notify({ message: "That task couldn't be opened.", tone: "error" }),
      );
  };
  /** What stands in its place once one leaves the list. */
  const beside = (item: InboxItem) => {
    const at = items.indexOf(item);
    return items[at + 1] ?? items[at - 1];
  };
  const leave = (item: InboxItem) => {
    if (item.id === inboxId) pick(beside(item));
  };
  const later = (item: InboxItem, until: Date, words: string) => {
    leave(item);
    void work.updateInbox(item, { snoozed_until: until.toISOString() });
    a.did(`It comes back ${words}`, () => work.updateInbox(item, { snoozed_until: null }));
  };
  /** Takes items out of the list, with a way back. */
  const removeAll = (gone: readonly InboxItem[], words: string, save: () => Promise<unknown>) => {
    if (!gone.length) return;
    const ids = gone.map((item) => item.id);
    const saved = work.changeInbox((known) => known.filter((item) => !ids.includes(item.id)), save);
    a.did(words, async () => {
      await saved;
      await work.changeInbox(
        (known) => [...known, ...gone].sort((one, other) => other.at.localeCompare(one.at)),
        () => tasksAPI.restoreInbox(place, ids),
      );
    });
  };
  return {
    items,
    snoozed,
    current,
    pick,
    step: (direction: -1 | 1) => {
      const at = current ? items.indexOf(current) : direction > 0 ? -1 : items.length;
      const next = items[Math.min(items.length - 1, Math.max(0, at + direction))];
      if (next) pick(next);
    },
    toggleRead: (item: InboxItem) => void work.updateInbox(item, { read: !item.read_at }),
    later,
    wake: (item: InboxItem) => void work.updateInbox(item, { snoozed_until: null }),
    remove: (item: InboxItem) => {
      leave(item);
      removeAll([item], "Deleted from your inbox", () => tasksAPI.deleteInboxItem(place, item.id));
    },
    readAll: () =>
      void work.changeInbox(
        (known) =>
          known.map((item) =>
            item.read_at ? item : { ...item, read_at: new Date().toISOString() },
          ),
        () => tasksAPI.readInbox(place),
      ),
    clear: (all: boolean) => {
      if (all || current?.read_at) pick(undefined);
      removeAll(
        items.filter((item) => all || item.read_at),
        all ? "Inbox cleared" : "Read items deleted",
        () => tasksAPI.clearInbox(place, all),
      );
    },
  };
}

export type InboxActions = ReturnType<typeof inboxActions>;
