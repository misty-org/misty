import { taskStatusName } from "@misty-ui/shared/tasks";
import type { InboxItem, ProjectHealth, SpaceProject } from "./projectTypes";
import { healthNames } from "./projectWords";
import { plainDay } from "./taskDates";
import type { TaskStatus } from "./taskTypes";

const text = (value: unknown) => (typeof value === "string" ? value : "");

/** The newest thing that happened, in one line. */
export function inboxLine(item: InboxItem, actor: string): string {
  const said = text(item.data.body);
  switch (item.kind) {
    case "assigned":
      return `${actor} assigned this to you`;
    case "mention":
      return said ? `${actor} mentioned you: ${said}` : `${actor} mentioned you in the description`;
    case "comment":
      return said ? `${actor}: ${said}` : `${actor} commented`;
    case "status":
      return `${actor} changed the status to ${taskStatusName(text(item.data.to) as TaskStatus)}`;
    case "reaction":
      return `${actor} reacted ${text(item.data.emoji)} to your comment`;
    case "reminder":
      return "You asked to be reminded";
    case "due":
      return item.data.due_on ? `Due ${plainDay(text(item.data.due_on))}` : "Due soon";
    case "project_lead":
      return `${actor} made you the lead`;
    case "project_update": {
      const health = healthNames[text(item.data.health) as ProjectHealth];
      return `${actor}${health ? ` said ${health.toLowerCase()}` : " wrote an update"}${said ? `: ${said}` : ""}`;
    }
  }
}

export const inboxTitle = (item: InboxItem, projects: readonly SpaceProject[]) =>
  item.task
    ? `${item.task.key} ${item.task.title}`
    : (projects.find((project) => project.id === item.project_id)?.name ?? "A project");

const asleep = (item: InboxItem, now: Date) =>
  Boolean(item.snoozed_until && new Date(item.snoozed_until) > now);

/** What the inbox lists now, the newest first. One that woke up counts from when it did. */
export function inboxShown(items: readonly InboxItem[], now = new Date()): InboxItem[] {
  const at = (item: InboxItem) =>
    item.snoozed_until && item.snoozed_until > item.at ? item.snoozed_until : item.at;
  return items.filter((item) => !asleep(item, now)).sort((a, b) => at(b).localeCompare(at(a)));
}

export const inboxSnoozed = (items: readonly InboxItem[], now = new Date()) =>
  items
    .filter((item) => asleep(item, now))
    .sort((a, b) => (a.snoozed_until ?? "").localeCompare(b.snoozed_until ?? ""));

export const inboxUnread = (items: readonly InboxItem[], now = new Date()) =>
  items.filter((item) => !item.read_at && !asleep(item, now)).length;

/** When something put off can come back. */
export function laterChoices(now = new Date()): { label: string; at: Date; words: string }[] {
  const morning = (days: number) => {
    const at = new Date(now);
    at.setDate(at.getDate() + days);
    at.setHours(9, 0, 0, 0);
    return at;
  };
  const toMonday = (8 - now.getDay()) % 7 || 7;
  return [
    { label: "In an hour", at: new Date(now.getTime() + 3_600_000), words: "in an hour" },
    { label: "Tomorrow", at: morning(1), words: "tomorrow at 9" },
    ...(toMonday > 1
      ? [{ label: "Next week", at: morning(toMonday), words: "on Monday at 9" }]
      : []),
    { label: "In a month", at: morning(30), words: "in a month" },
  ];
}
