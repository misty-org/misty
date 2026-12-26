import { notify } from "@misty/ui";
import { inboxListed } from "@misty/work/tasks/inbox_look";
import { inboxShown } from "@misty/work/tasks/inbox_words";
import type { InboxItem } from "@misty/work/tasks/project_types";
import { tasksAPI } from "./tasks_api";
import type { TaskPageActions } from "./use_task_page_actions";
import type { TasksPageState } from "./use_tasks_page_state";

/** What the inbox lists, and what can be done with one of it or with all of it. */
export function inboxActions(s: TasksPageState, a: TaskPageActions) {
  const { work, place, inboxId, setInboxId, setFocusId, setFetched, findTask } = s;
  const projectOf = (item: InboxItem) =>
    item.project_id ?? findTask(item.task?.id ?? null)?.project_id;
  const { items, snoozed } = inboxListed(
    work.inbox,
    s.inboxLook.look,
    projectOf,
    inboxId ? { id: inboxId, wasUnread: s.inboxWasUnread } : undefined,
  );
  /** Nothing is left out, so what is done to all of it is done to the whole inbox. */
  const whole = items.length === inboxShown(work.inbox).length;
  const listed = [...items, ...snoozed];
  const current = listed.find((item) => item.id === inboxId);
  const pick = (item: InboxItem | undefined) => {
    setInboxId(item?.id ?? null);
    const taskId = item?.task?.id;
    setFocusId(taskId ?? null);
    if (!item) return;
    if (item.id !== inboxId) s.setInboxWasUnread(!item.read_at);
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
    projectOf,
    whole,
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
    /** Marks what is listed as read. What a filter leaves out stays as it is. */
    readAll: () => {
      const unread = items.filter((item) => !item.read_at).map((item) => item.id);
      if (!whole && !unread.length) return;
      void work.changeInbox(
        (known) =>
          known.map((item) =>
            item.read_at || !(whole || unread.includes(item.id))
              ? item
              : { ...item, read_at: new Date().toISOString() },
          ),
        () =>
          whole
            ? tasksAPI.readInbox(place)
            : Promise.all(unread.map((id) => tasksAPI.updateInboxItem(place, id, { read: true }))),
      );
    },
    /** Deletes what is listed, or only what was read of it. */
    clear: (all: boolean) => {
      const gone = items.filter((item) => all || item.read_at);
      if (all || current?.read_at) pick(undefined);
      removeAll(gone, all && whole ? "Inbox cleared" : `${gone.length} deleted`, () =>
        whole
          ? tasksAPI.clearInbox(place, all)
          : Promise.all(gone.map((item) => tasksAPI.deleteInboxItem(place, item.id))),
      );
    },
  };
}

export type InboxActions = ReturnType<typeof inboxActions>;
