import {
  taskPriorities,
  taskPriorityName,
  taskStatusName,
  taskStatuses,
} from "@misty-ui/shared/tasks";
import { inboxShown, inboxSnoozed } from "./inboxWords";
import type { InboxItem, InboxKind } from "./projectTypes";

export type InboxSubject = "kind" | "from" | "project" | "priority" | "status";

/** How a person's inbox is ordered and what it leaves out. */
export interface InboxLook {
  oldestFirst: boolean;
  unreadFirst: boolean;
  /** Lists what was read already. */
  read: boolean;
  /** Lists what is put off, under the rest. */
  snoozed: boolean;
  /** Any of the values of each. */
  only: Partial<Record<InboxSubject, string[]>>;
}

export const defaultInboxLook: InboxLook = {
  oldestFirst: false,
  unreadFirst: false,
  read: true,
  snoozed: true,
  only: {},
};

export const inboxSubjectNames: Record<InboxSubject, string> = {
  kind: "Type",
  from: "From",
  project: "Project",
  priority: "Priority",
  status: "Status",
};
const subjects = Object.keys(inboxSubjectNames) as InboxSubject[];

const kindNames: Record<InboxKind, string> = {
  assigned: "Assigned to you",
  mention: "Mentions",
  comment: "Comments",
  status: "Status changes",
  reaction: "Reactions",
  reminder: "Reminders",
  due: "Due dates",
  project_lead: "Projects you lead",
  project_update: "Project updates",
};

/** What an item of the inbox is looked up in, as it holds only the short form of its task. */
export interface InboxFrom {
  projectOf(item: InboxItem): string | undefined;
  nameOf(userId: string): string;
  projectName(projectId: string): string;
}

function inboxValue(
  item: InboxItem,
  subject: InboxSubject,
  projectOf: InboxFrom["projectOf"],
): string | undefined {
  switch (subject) {
    case "kind":
      return item.kind;
    case "from":
      return item.actor_user_id;
    case "project":
      return projectOf(item);
    case "priority":
      return item.task?.priority;
    case "status":
      return item.task?.status;
  }
}

const orders: Partial<Record<InboxSubject, readonly string[]>> = {
  kind: Object.keys(kindNames),
  priority: taskPriorities,
  status: taskStatuses,
};

/** What can be picked for a subject: only what the inbox has, and what is picked already. */
export function inboxChoices(
  items: readonly InboxItem[],
  subject: InboxSubject,
  look: InboxLook,
  from: InboxFrom,
): { value: string; label: string }[] {
  const found = new Set(look.only[subject]);
  for (const item of items) {
    const value = inboxValue(item, subject, from.projectOf);
    if (value) found.add(value);
  }
  const labelOf = (value: string) => {
    switch (subject) {
      case "kind":
        return kindNames[value as InboxKind] ?? value;
      case "from":
        return from.nameOf(value);
      case "project":
        return from.projectName(value);
      case "priority":
        return taskPriorityName(value as Parameters<typeof taskPriorityName>[0]);
      case "status":
        return taskStatusName(value as Parameters<typeof taskStatusName>[0]);
    }
  };
  const choices = [...found].map((value) => ({ value, label: labelOf(value) }));
  const order = orders[subject];
  return choices.sort((a, b) =>
    order
      ? order.indexOf(a.value) - order.indexOf(b.value)
      : a.label.localeCompare(b.label, undefined, { sensitivity: "base" }),
  );
}

export const inboxNarrowed = (look: InboxLook) =>
  Object.values(look.only).some((values) => values.length);

/**
 * The inbox as its look has it: what is there now, and what is put off. The item that is open stays
 * where it was, though opening it marked it as read.
 */
export function inboxListed(
  items: readonly InboxItem[],
  look: InboxLook,
  projectOf: InboxFrom["projectOf"],
  open?: { id: string; wasUnread: boolean },
  now = new Date(),
): { items: InboxItem[]; snoozed: InboxItem[] } {
  const matches = (item: InboxItem) =>
    subjects.every((subject) => {
      const values = look.only[subject];
      if (!values?.length) return true;
      const value = inboxValue(item, subject, projectOf);
      return value !== undefined && values.includes(value);
    });
  const unread = (item: InboxItem) =>
    !item.read_at || Boolean(open?.wasUnread && item.id === open.id);
  const shown = inboxShown(items, now).filter(
    (item) => matches(item) && (look.read || unread(item) || item.id === open?.id),
  );
  if (look.oldestFirst) shown.reverse();
  return {
    items: look.unreadFirst
      ? [...shown.filter(unread), ...shown.filter((item) => !unread(item))]
      : shown,
    snoozed: look.snoozed ? inboxSnoozed(items, now).filter(matches) : [],
  };
}

const isRecord = (value: unknown): value is Record<string, unknown> =>
  Boolean(value) && typeof value === "object" && !Array.isArray(value);

/** A look as it was kept, with anything that isn't known left as it starts. */
export function readInboxLook(stored: unknown): Partial<InboxLook> {
  if (!isRecord(stored)) return {};
  const look: Partial<InboxLook> = {};
  for (const key of ["oldestFirst", "unreadFirst", "read", "snoozed"] as const)
    if (typeof stored[key] === "boolean") look[key] = stored[key];
  if (isRecord(stored.only)) {
    const { only } = stored;
    look.only = Object.fromEntries(
      subjects.flatMap((subject) => {
        const values = only[subject];
        return Array.isArray(values)
          ? [[subject, values.filter((value): value is string => typeof value === "string")]]
          : [];
      }),
    );
  }
  return look;
}
