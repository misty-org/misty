import {
  dayLabel,
  taskPriorities,
  taskPriorityName,
  taskStatuses,
  taskStatusName,
} from "@misty/ui/tasks";
import { picks } from "./task_fields";
import type { ProjectField, SpaceTask, TaskLabel, TaskPriority, TaskStatus } from "./task_types";
import {
  assigneeKey,
  setSubject,
  subjectField,
  type BaseSubject,
  type DateCondition,
  type FilterSubject,
  type SubjectFilter,
  type TaskFilter,
} from "./task_view";

export const filterSubjects: BaseSubject[] = [
  "status",
  "assignee",
  "priority",
  "labels",
  "start",
  "due",
];

const subjectNames: Record<BaseSubject, string> = {
  status: "Status",
  assignee: "Assignee",
  priority: "Priority",
  labels: "Labels",
  start: "Start date",
  due: "Due date",
};

export interface FilterOption {
  value: string;
  label: string;
  /** What is drawn before it. */
  status?: TaskStatus;
  priority?: TaskPriority;
  labelTone?: number;
  /** A member's ID, or empty for no one. */
  userId?: string;
}

const fieldOf = (subject: FilterSubject, fields: readonly ProjectField[]) => {
  const id = subjectField(subject);
  return id ? fields.find((field) => field.id === id) : undefined;
};

export const subjectName = (subject: FilterSubject, fields: readonly ProjectField[]) =>
  subjectField(subject)
    ? (fieldOf(subject, fields)?.name ?? "Field")
    : subjectNames[subject as BaseSubject];

export const isDateSubject = (subject: FilterSubject, fields: readonly ProjectField[]) =>
  subject === "start" || subject === "due" || fieldOf(subject, fields)?.kind === "date";

function fieldOptions(field: ProjectField): FilterOption[] {
  switch (field.kind) {
    case "select":
    case "multiselect":
      return [
        ...field.options.map((option) => ({ value: option, label: option })),
        { value: "none", label: "Not set" },
      ];
    case "checkbox":
      return [
        { value: "true", label: "Checked" },
        { value: "false", label: "Not checked" },
      ];
    default:
      return [
        { value: "set", label: "Set" },
        { value: "none", label: "Not set" },
      ];
  }
}

/** What a list can be narrowed to by one of its facts. */
export function filterOptions(
  subject: FilterSubject,
  from: {
    members: readonly { user_id: string; name: string }[];
    labels: readonly TaskLabel[];
    me: string;
    fields?: readonly ProjectField[];
  },
): FilterOption[] {
  if (subjectField(subject)) {
    const field = fieldOf(subject, from.fields ?? []);
    return field ? fieldOptions(field) : [];
  }
  switch (subject as BaseSubject) {
    case "status":
      return taskStatuses.map((status) => ({
        value: status,
        label: taskStatusName(status),
        status,
      }));
    case "priority":
      return taskPriorities.map((priority) => ({
        value: priority,
        label: taskPriorityName(priority),
        priority,
      }));
    case "assignee":
      return [
        { value: "none", label: "No one", userId: "" },
        ...[...from.members]
          .sort((a, b) => (a.user_id === from.me ? -1 : b.user_id === from.me ? 1 : 0))
          .map((member) => ({
            value: `user:${member.user_id}`,
            label: member.user_id === from.me ? `${member.name} (you)` : member.name,
            userId: member.user_id,
          })),
      ];
    case "labels":
      return from.labels.map((label) => ({
        value: label.id,
        label: label.name,
        labelTone: label.tone,
      }));
    case "start":
      return [{ value: "none", label: "No start date" }];
    case "due":
      return [
        { value: "this_week", label: "Due this week" },
        { value: "next_week", label: "Due next week" },
        { value: "none", label: "No due date" },
      ];
  }
}

/** How many tasks have it, for the choices that can be counted. */
export function filterOptionCount(
  subject: FilterSubject,
  value: string,
  tasks: readonly SpaceTask[],
) {
  const fieldId = subjectField(subject);
  if (fieldId) {
    if (value === "none" || value === "set" || value === "false" || value === "true")
      return undefined;
    return tasks.filter((task) =>
      picks(task.fields?.[fieldId] ?? "")
        .concat(task.fields?.[fieldId] ?? "")
        .includes(value),
    ).length;
  }
  switch (subject) {
    case "status":
      return tasks.filter((task) => task.status === value).length;
    case "priority":
      return tasks.filter((task) => task.priority === value).length;
    case "assignee":
      return tasks.filter((task) => assigneeKey(task) === value).length;
    case "labels":
      return tasks.filter((task) => task.label_ids.includes(value)).length;
    default:
      return undefined;
  }
}

export type FilterOperator = "is" | "any" | "all" | "not";

const takesSeveral = (subject: FilterSubject, fields: readonly ProjectField[]) =>
  subject === "labels" || fieldOf(subject, fields)?.kind === "multiselect";

export function operatorsFor(
  item: SubjectFilter,
  fields: readonly ProjectField[],
): { value: FilterOperator; label: string }[] {
  const many = item.values.length + (item.condition ? 1 : 0) > 1;
  if (takesSeveral(item.subject, fields))
    return [
      { value: "any", label: many ? "include any of" : "include" },
      { value: "all", label: "include all of" },
      { value: "not", label: "exclude" },
    ];
  return [
    { value: "is", label: many ? "is any of" : "is" },
    { value: "not", label: many ? "is none of" : "is not" },
  ];
}

export function operatorOf(item: SubjectFilter, fields: readonly ProjectField[]): FilterOperator {
  if (item.negated) return "not";
  if (takesSeveral(item.subject, fields)) return item.all ? "all" : "any";
  return "is";
}

export const subjectFilter = (filter: TaskFilter, subject: FilterSubject): SubjectFilter =>
  filter.subjects.find((item) => item.subject === subject) ?? {
    subject,
    values: [],
    negated: false,
  };

export const setOperator = (filter: TaskFilter, item: SubjectFilter, operator: FilterOperator) =>
  setSubject(filter, { ...item, negated: operator === "not", all: operator === "all" });

/** Lets every fact go and keeps what was searched for. */
export const resetFilters = (filter: TaskFilter): TaskFilter => ({ ...filter, subjects: [] });

export function conditionWords(condition: DateCondition) {
  switch (condition.kind) {
    case "on":
      return `On ${dayLabel(condition.day)}`;
    case "before":
      return `Before ${dayLabel(condition.day)}`;
    case "after":
      return `After ${dayLabel(condition.day)}`;
    case "between":
      return `${dayLabel(condition.from)} – ${dayLabel(condition.to)}`;
  }
}

export const conditionKinds: { value: DateCondition["kind"]; label: string }[] = [
  { value: "on", label: "On" },
  { value: "before", label: "Before" },
  { value: "after", label: "After" },
  { value: "between", label: "Between" },
];

/** The days picked, as a condition. A span that ends before it starts is its first day. */
export const conditionFrom = (
  kind: DateCondition["kind"],
  first: string,
  second: string,
): DateCondition =>
  kind === "between"
    ? { kind, from: first, to: second < first ? first : second }
    : { kind, day: first };
