import {
  addDays,
  dayString,
  taskPriorities,
  taskPriorityName,
  taskStatusName,
} from "@misty-ui/shared/tasks";
import { cycleName } from "./cycles";
import type { SpaceProject, TeamCycle } from "./projectTypes";
import { statusChoiceChange } from "./taskColumns";
import type { TaskGrouping } from "./taskDisplay";
import { labelChoices, leadingLabel, type LabelChoice } from "./taskLabels";
import {
  defaultColumns,
  taskColumn,
  taskIsOpen,
  type TeamColumn,
  type TeamSetup,
  type SpaceTeam,
  type SpaceTask,
  type TaskChange,
  type TaskLabel,
  type TaskPriority,
  type TaskStatus,
} from "./taskTypes";

export interface TaskGroup {
  key: string;
  title: string;
  tasks: SpaceTask[];
  /** What its tasks are when they are only read once someone looks at them. */
  read?: "finished" | "archived";
  /** What is drawn before its name. */
  kind?: TaskStatus;
  priority?: TaskPriority;
  labelTone?: number;
  /** A member's ID, or empty for no one. */
  userId?: string;
  teamId?: string;
  projectId?: string;
  /**
   * What puts a task in it: one that is dropped there, or a new one. Nothing when a task can't be
   * put there that way.
   */
  change?(task: Pick<SpaceTask, "space_id" | "label_ids">): TaskChange | undefined;
}

/** What tasks are grouped from. */
export interface GroupingFrom {
  teams: readonly SpaceTeam[];
  labels: readonly TaskLabel[];
  projects?: readonly SpaceProject[];
  cycles?: readonly TeamCycle[];
  members: readonly { user_id: string; name: string }[];
  me: string;
  /** Given for one team's tasks, which have their own columns. */
  setup?: TeamSetup;
}

export const columnKey = (column: TeamColumn) => column.id || `kind:${column.kind}`;

export function taskColumnKey(task: SpaceTask, setup: TeamSetup | undefined) {
  const column = taskColumn(task, setup);
  return column ? columnKey(column) : `kind:${task.status}`;
}

/** Tasks under when they are due. */
export function dueGroups(tasks: readonly SpaceTask[], now = new Date()): TaskGroup[] {
  const today = dayString(now);
  const weekEnd = dayString(addDays(now, 7));
  const due = (test: (day: string) => boolean) =>
    tasks.filter((task) => task.due_on !== undefined && test(task.due_on));
  return [
    { key: "due:overdue", title: "Overdue", tasks: due((day) => day < today) },
    {
      key: "due:today",
      title: "Today",
      tasks: due((day) => day === today),
      change: () => ({ due_on: today }),
    },
    { key: "due:week", title: "This week", tasks: due((day) => day > today && day <= weekEnd) },
    { key: "due:later", title: "Later", tasks: due((day) => day > weekEnd) },
    {
      key: "due:none",
      title: "No due date",
      tasks: tasks.filter((task) => !task.due_on),
      change: () => ({ due_on: "" }),
    },
  ];
}

/** Tasks under the columns of their team, or the usual ones. */
export function columnGroups(tasks: readonly SpaceTask[], setup: TeamSetup | undefined) {
  const planned = tasks.filter(
    ({ status }) => status !== "canceled" && status !== "backlog" && status !== "triage",
  );
  return (setup?.columns ?? defaultColumns).map((column) => {
    const key = columnKey(column);
    return {
      key,
      title: column.name,
      kind: column.kind,
      tasks: planned.filter((task) => taskColumnKey(task, setup) === key),
      change: () => statusChoiceChange(key),
    };
  });
}

export const statusGroup = (
  tasks: readonly SpaceTask[],
  status: "triage" | "backlog" | "canceled",
): TaskGroup => ({
  key: status,
  title: taskStatusName(status),
  kind: status,
  tasks: tasks.filter((task) => task.status === status),
  change: () => ({ status }),
  ...(status === "canceled" ? { read: "finished" as const } : {}),
});

const teamGroups = (tasks: readonly SpaceTask[], teams: readonly SpaceTeam[]) =>
  teams.map((team): TaskGroup => ({
    key: `team:${team.id}`,
    title: team.name,
    teamId: team.id,
    tasks: tasks.filter((task) => task.team_id === team.id),
  }));

const priorityGroups = (tasks: readonly SpaceTask[]) =>
  taskPriorities.map((priority): TaskGroup => ({
    key: `priority:${priority}`,
    title: taskPriorityName(priority),
    priority,
    tasks: tasks.filter((task) => task.priority === priority),
    change: () => ({ priority }),
  }));

/** Tasks under who has them: the person, then everyone else by name, then no one. */
function assigneeGroups(tasks: readonly SpaceTask[], { members, me }: GroupingFrom): TaskGroup[] {
  const known = new Set(members.map((member) => member.user_id));
  const gone = tasks.flatMap(({ assignee_user_id: id }) => (id && !known.has(id) ? [id] : []));
  const people = [
    ...[...members].sort((a, b) =>
      a.user_id === me ? -1 : b.user_id === me ? 1 : a.name.localeCompare(b.name),
    ),
    ...[...new Set(gone)].map((user_id) => ({ user_id, name: "Someone who left" })),
  ];
  return [...people, { user_id: "", name: "No one" }].map(({ user_id: id, name }) => ({
    key: `assignee:${id}`,
    title: name,
    userId: id,
    tasks: tasks.filter((task) => (task.assignee_user_id ?? "") === id),
    change: () => ({ assignee_user_id: id }),
  }));
}

/** Tasks under their first label, so that each is listed once. */
function labelGroups(tasks: readonly SpaceTask[], labels: readonly TaskLabel[]): TaskGroup[] {
  const choices = labelChoices(labels);
  const without = (ids: readonly string[], choice: LabelChoice | undefined) =>
    ids.filter((id) => !choice?.ids.includes(id));
  return [
    ...choices.map((choice): TaskGroup => ({
      key: `label:${choice.value}`,
      title: choice.name,
      labelTone: choice.tone,
      tasks: tasks.filter((task) => leadingLabel(task, choices) === choice),
      change: (task) => {
        const own = labels.find(
          (label) => choice.ids.includes(label.id) && label.space_id === task.space_id,
        );
        const rest = without(without(task.label_ids, leadingLabel(task, choices)), choice);
        return own && { label_ids: [...rest, own.id] };
      },
    })),
    {
      key: "label:",
      title: "No label",
      tasks: tasks.filter((task) => !leadingLabel(task, choices)),
      change: () => ({ label_ids: [] }),
    },
  ];
}

/** Tasks under something they can be in one of, with those in none at the end. */
function memberGroups(
  tasks: readonly SpaceTask[],
  field: "project_id" | "milestone_id" | "cycle_id",
  choices: readonly Pick<TaskGroup, "key" | "title" | "projectId">[],
  none: string,
): TaskGroup[] {
  const known = new Set(choices.map(({ key }) => key));
  return [
    ...choices.map((choice) => ({
      ...choice,
      tasks: tasks.filter((task) => task[field] === choice.key),
      change: () => ({ [field]: choice.key }),
    })),
    {
      key: `${field}:none`,
      title: none,
      tasks: tasks.filter((task) => !task[field] || !known.has(task[field])),
      change: () => ({ [field]: "" }),
    },
  ];
}

/** Tasks under anything but their status, which has groups that are read apart. */
export function valueGroups(
  tasks: readonly SpaceTask[],
  groupBy: Exclude<TaskGrouping, "status">,
  from: GroupingFrom,
): TaskGroup[] {
  switch (groupBy) {
    case "due":
      return dueGroups(tasks);
    case "team":
      return teamGroups(tasks, from.teams);
    case "project":
      return memberGroups(
        tasks,
        "project_id",
        (from.projects ?? []).map(({ id, name }) => ({ key: id, title: name, projectId: id })),
        "No project",
      );
    case "milestone":
      return memberGroups(
        tasks,
        "milestone_id",
        (from.projects ?? []).flatMap(({ milestones }) =>
          milestones.map(({ id, name }) => ({ key: id, title: name })),
        ),
        "No milestone",
      );
    case "cycle":
      return memberGroups(
        tasks,
        "cycle_id",
        (from.cycles ?? []).map((cycle) => ({ key: cycle.id, title: cycleName(cycle) })),
        "No cycle",
      );
    case "priority":
      return priorityGroups(tasks);
    case "assignee":
      return assigneeGroups(tasks, from);
    case "label":
      return labelGroups(tasks, from.labels);
    case "none":
      return [{ key: "none", title: "Tasks", tasks: [...tasks] }];
  }
}

/** What cuts every group of a list, or every column of a board, the same way. */
export function subGroups(
  tasks: readonly SpaceTask[],
  groupBy: TaskGrouping,
  from: GroupingFrom,
): TaskGroup[] {
  if (groupBy === "none") return [];
  const all =
    groupBy === "status"
      ? taskGroups(tasks, "status", from).map(({ read: _read, ...group }): TaskGroup => group)
      : valueGroups(tasks, groupBy, from);
  return all.filter((group) => group.tasks.length);
}

/** Where one group crosses another. */
export function crossing(group: TaskGroup, sub: TaskGroup): TaskGroup {
  const held = new Set(sub.tasks.map((task) => task.id));
  return {
    ...sub,
    key: `${group.key}/${sub.key}`,
    tasks: group.tasks.filter((task) => held.has(task.id)),
  };
}

/**
 * What puts a task in every one of some groups at once, or nothing when one of them can't take it
 * that way. A group that holds it already asks for nothing.
 */
export function changeInto(
  parts: readonly TaskGroup[],
  task: Pick<SpaceTask, "space_id" | "label_ids"> & { id?: string },
): TaskChange | undefined {
  let change: TaskChange = {};
  for (const part of parts) {
    if (part.teamId || part.key === "none") continue;
    if (task.id && part.tasks.some((item) => item.id === task.id)) continue;
    const next = part.change?.(task);
    if (!next) return undefined;
    change = { ...change, ...next };
  }
  return change;
}

/** A list's columns: what is furthest along first, and finished work apart. */
export const listColumns = <Column extends { kind: TeamColumn["kind"] }>(columns: Column[]) => ({
  open: columns.filter((column) => column.kind !== "done").reverse(),
  finished: columns.filter((column) => column.kind === "done"),
});

/** A list's tasks under its headings: the backlog and finished work come last. */
export function taskGroups(
  tasks: readonly SpaceTask[],
  groupBy: TaskGrouping,
  from: GroupingFrom,
): TaskGroup[] {
  const kept = tasks.filter((task) => !task.archived_at);
  if (groupBy !== "status")
    return valueGroups(
      kept.filter((task) => taskIsOpen(task)),
      groupBy,
      from,
    );
  const { open, finished } = listColumns(columnGroups(kept, from.setup));
  return [
    statusGroup(kept, "triage"),
    ...open,
    statusGroup(kept, "backlog"),
    ...finished.map((column): TaskGroup => ({ ...column, read: "finished" })),
    statusGroup(kept, "canceled"),
    {
      key: "archived",
      title: "Archived",
      tasks: tasks.filter((task) => task.archived_at),
      read: "archived",
    },
  ];
}
