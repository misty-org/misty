import { taskPriorityName, taskStatusName } from "@misty-ui/shared/tasks";
import { plainDay } from "./taskDates";
import type { TaskActivity, TaskLabel, TaskPriority, TaskStatus } from "./taskTypes";

/** Who did something, by their name here or on GitHub. */
export function who(
  people: { members: readonly { user_id: string; name: string }[] },
  userId?: string,
  github?: string,
) {
  if (userId) return people.members.find((member) => member.user_id === userId)?.name ?? "Someone";
  return github ? `${github} on GitHub` : "Someone";
}

/** Who did what an entry tells of, or Misty where a rule of the team did it. */
export const doer = (
  people: { members: readonly { user_id: string; name: string }[] },
  entry: Pick<TaskActivity, "actor_user_id" | "actor_github" | "data">,
) => (entry.data?.by_rule ? "Misty" : who(people, entry.actor_user_id, entry.actor_github));

const relationWords: Record<string, string> = {
  blocks: "as blocking",
  blocked_by: "as blocked by",
  related: "as related to",
  duplicate: "as a duplicate of",
  duplicated_by: "as duplicated by",
};

/** What was done to a task, in the words that follow the person's name. */
export function said(
  entry: TaskActivity,
  people: { members: readonly { user_id: string; name: string }[] },
  labels: TaskLabel[],
): string {
  const data = entry.data ?? {};
  const to = typeof data.to === "string" ? data.to : "";
  const from = typeof data.from === "string" ? data.from : "";
  switch (entry.kind) {
    case "created":
      if (typeof data.copied_from === "string") return `made this as a copy of ${data.copied_from}`;
      if (typeof data.repeats === "string") return `made this as the next of ${data.repeats}`;
      return "made this";
    case "column":
      return `moved it to ${String(data.to ?? "another column")}`;
    case "field":
      return data.to
        ? `set ${String(data.name)} to ${String(data.to)}`
        : `cleared ${String(data.name)}`;
    case "recurrence":
      return data.on ? "set it to repeat" : "stopped it repeating";
    case "time": {
      const total = Number(data.seconds ?? 0);
      const hours = Math.floor(total / 3600);
      const minutes = Math.round((total % 3600) / 60);
      return `logged ${hours ? `${hours}h ` : ""}${minutes}m`;
    }
    case "status":
      return typeof data.by_pr === "number"
        ? `moved it from ${taskStatusName(from as TaskStatus)} to ${taskStatusName(to as TaskStatus)} with #${data.by_pr}`
        : from
          ? `moved it from ${taskStatusName(from as TaskStatus)} to ${taskStatusName(to as TaskStatus)}`
          : `moved it to ${taskStatusName(to as TaskStatus)}`;
    case "priority":
      return from
        ? `changed the priority from ${taskPriorityName(from as TaskPriority)} to ${taskPriorityName(to as TaskPriority)}`
        : `set the priority to ${taskPriorityName(to as TaskPriority)}`;
    case "title":
      return from ? `renamed it from “${from}” to “${to}”` : "renamed it";
    case "description":
      return "changed the description";
    case "assignee": {
      const user = typeof data.user_id === "string" ? data.user_id : "";
      if (user && user === entry.actor_user_id) return "took it on";
      return user ? `gave it to ${who(people, user)}` : "took it off whoever had it";
    }
    case "labels": {
      const names = (Array.isArray(data.to) ? data.to : [])
        .map((id) => labels.find((label) => label.id === id)?.name)
        .filter(Boolean);
      return names.length ? `labeled it ${names.join(", ")}` : "took its labels off";
    }
    case "due":
      if (!to) return "took its due date off";
      return from
        ? `moved the due date from ${plainDay(from)} to ${plainDay(to)}`
        : `set it due ${plainDay(to)}`;
    case "start":
      if (!to) return "took its start date off";
      return from
        ? `moved the start from ${plainDay(from)} to ${plainDay(to)}`
        : `set it to start ${plainDay(to)}`;
    case "project":
      return to ? `added it to ${to}` : "took it out of its project";
    case "milestone":
      return to ? `put it in the milestone ${to}` : "took it out of its milestone";
    case "cycle":
      return to ? `put it in ${to}` : "took it out of its cycle";
    case "estimate":
      return to ? `set the estimate to ${to}` : "took its estimate off";
    case "parent":
      return to ? "made it a subtask" : "made it a task of its own";
    case "relation": {
      const kind = typeof data.kind === "string" ? data.kind : "related";
      const task = typeof data.task === "string" ? data.task : "a task";
      return data.added ? `linked ${task} ${relationWords[kind] ?? "to it"}` : `unlinked ${task}`;
    }
    case "link": {
      const title =
        typeof data.title === "string" && data.title ? data.title : String(data.url ?? "a link");
      return data.added ? `added the link ${title}` : `removed the link ${title}`;
    }
    case "attachment": {
      const names = Array.isArray(data.names) ? data.names.join(", ") : "a file";
      return data.added ? `attached ${names}` : `removed ${names}`;
    }
    case "moved":
      return typeof data.to_team === "string"
        ? `moved it to ${data.to_team} from ${String(data.from ?? "another team")}`
        : "moved it from another team";
    case "pr_linked":
      return `linked #${data.number}`;
    case "pr_merged":
      return `merged #${data.number}`;
    case "pr_closed":
      return `closed #${data.number}`;
    case "pr_open":
      return `reopened #${data.number}`;
    case "archived":
      return "archived it";
    case "restored":
      return "brought it back";
    default:
      return "changed it";
  }
}
