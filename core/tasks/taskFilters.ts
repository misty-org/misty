import {
  dayLabel,
  taskPriorities,
  taskPriorityName,
  taskStatuses,
  taskStatusName,
} from "@misty-ui/shared/tasks";
import { picks } from "./taskFields";
import { cycleName } from "./cycles";
import { estimateChoices } from "./estimates";
import type { SpaceProject, TeamCycle } from "./projectTypes";
import { labelChoiceIds, labelChoices } from "./taskLabels";
import type {
  EstimateScale,
  TeamField,
  SpaceTeam,
  SpaceTask,
  TaskLabel,
  TaskPriority,
  TaskStatus,
} from "./taskTypes";
import {
  assigneeKey,
  estimateKey,
  personKey,
  relationMatches,
  setSubject,
  subjectField,
  type BaseSubject,
  type DateCondition,
  type FilterSubject,
  type SubjectFilter,
  type TaskFilter,
} from "./taskView";

export const filterSubjects: BaseSubject[] = [
  "status",
  "assignee",
  "priority",
  "labels",
  "team",
  "project",
  "milestone",
  "cycle",
  "estimate",
  "relation",
  "due",
  "start",
  "creator",
  "created",
  "updated",
];

const subjectNames: Record<BaseSubject, string> = {
  status: "Status",
  assignee: "Assignee",
  priority: "Priority",
  labels: "Labels",
  team: "Team",
  project: "Project",
  milestone: "Milestone",
  cycle: "Cycle",
  estimate: "Estimate",
  relation: "Relations",
  due: "Due date",
  start: "Start date",
  creator: "Creator",
  created: "Created",
  updated: "Updated",
};

const dateSubjects: readonly FilterSubject[] = ["start", "due", "created", "updated"];

export interface FilterOption {
  value: string;
  label: string;
  /** What is drawn before it. */
  status?: TaskStatus;
  priority?: TaskPriority;
  labelTone?: number;
  /** A member's ID, or empty for no one. */
  userId?: string;
  teamId?: string;
  projectId?: string;
}

/** What the choices are made from. */
export interface FilterFrom {
  members: readonly { user_id: string; name: string }[];
  labels: readonly TaskLabel[];
  teams: readonly Pick<SpaceTeam, "id" | "name">[];
  projects?: readonly Pick<SpaceProject, "id" | "name" | "milestones" | "icon" | "tone">[];
  cycles?: readonly TeamCycle[];
  /** Which sizes tasks can have. */
  estimates?: EstimateScale;
  me: string;
  fields?: readonly TeamField[];
}

const fieldOf = (subject: FilterSubject, fields: readonly TeamField[]) => {
  const id = subjectField(subject);
  return id ? fields.find((field) => field.id === id) : undefined;
};

export const subjectName = (subject: FilterSubject, fields: readonly TeamField[]) =>
  subjectField(subject)
    ? (fieldOf(subject, fields)?.name ?? "Field")
    : subjectNames[subject as BaseSubject];

export const isDateSubject = (subject: FilterSubject, fields: readonly TeamField[]) =>
  dateSubjects.includes(subject) || fieldOf(subject, fields)?.kind === "date";

function fieldOptions(field: TeamField): FilterOption[] {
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

/** The person first, then everyone else. */
const peopleOptions = ({ members, me }: FilterFrom): FilterOption[] =>
  [...members]
    .sort((a, b) => (a.user_id === me ? -1 : b.user_id === me ? 1 : 0))
    .map((member) => ({
      value: personKey(member.user_id),
      label: member.user_id === me ? `${member.name} (you)` : member.name,
      userId: member.user_id,
    }));

const pastDays: FilterOption[] = [
  { value: "today", label: "Today" },
  { value: "this_week", label: "This week" },
  { value: "last_week", label: "Last week" },
];

/** What a list can be narrowed to by one of its facts. */
export function filterOptions(subject: FilterSubject, from: FilterFrom): FilterOption[] {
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
      return [{ value: "none", label: "No one", userId: "" }, ...peopleOptions(from)];
    case "creator":
      return peopleOptions(from);
    case "labels":
      return labelChoices(from.labels).map(({ value, name, tone }) => ({
        value,
        label: name,
        labelTone: tone,
      }));
    case "team":
      return from.teams.map(({ id, name }) => ({ value: id, label: name, teamId: id }));
    case "project":
      return [
        ...(from.projects ?? []).map(({ id, name }) => ({ value: id, label: name, projectId: id })),
        { value: "none", label: "No project" },
      ];
    case "milestone":
      return [
        ...(from.projects ?? []).flatMap(({ milestones }) =>
          milestones.map(({ id, name }) => ({ value: id, label: name })),
        ),
        { value: "none", label: "No milestone" },
      ];
    case "cycle":
      return [
        ...(from.cycles ?? []).map((cycle) => ({ value: cycle.id, label: cycleName(cycle) })),
        { value: "none", label: "No cycle" },
      ];
    case "estimate":
      return [
        ...estimateChoices(from.estimates || "linear").map(({ value, label }) => ({
          value: String(value),
          label,
        })),
        { value: "none", label: "No estimate" },
      ];
    case "relation":
      return [
        { value: "blocked", label: "Blocked" },
        { value: "blocks", label: "Blocking others" },
        { value: "parent", label: "Has subtasks" },
        { value: "subtask", label: "Is a subtask" },
        { value: "repeats", label: "Repeats" },
      ];
    case "created":
    case "updated":
      return pastDays;
    case "start":
      return [
        { value: "this_week", label: "Starts this week" },
        { value: "next_week", label: "Starts next week" },
        { value: "none", label: "No start date" },
      ];
    case "due":
      return [
        { value: "overdue", label: "Overdue" },
        { value: "today", label: "Due today" },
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
    case "labels": {
      const ids = labelChoiceIds(value);
      return tasks.filter((task) => ids.some((id) => task.label_ids.includes(id))).length;
    }
    case "team":
      return tasks.filter((task) => task.team_id === value).length;
    case "project":
      return tasks.filter((task) => (task.project_id || "none") === value).length;
    case "milestone":
      return tasks.filter((task) => (task.milestone_id || "none") === value).length;
    case "cycle":
      return tasks.filter((task) => (task.cycle_id || "none") === value).length;
    case "estimate":
      return tasks.filter((task) => estimateKey(task) === value).length;
    case "relation":
      return tasks.filter((task) => relationMatches(task, value)).length;
    case "creator":
      return tasks.filter((task) => personKey(task.created_by_user_id) === value).length;
    default:
      return undefined;
  }
}

/** Whether two choices are the same one. A label's is, when it stands for any of the same labels. */
const sameChoice = (subject: FilterSubject, one: string, other: string) =>
  subject === "labels"
    ? labelChoiceIds(one).some((id) => labelChoiceIds(other).includes(id))
    : one === other;

export const choicePicked = ({ subject, values }: SubjectFilter, value: string) =>
  values.some((item) => sameChoice(subject, item, value));

/** The filter with one choice of a fact turned on or off. */
export function setChoice(
  filter: TaskFilter,
  subject: FilterSubject,
  value: string,
  on: boolean,
): TaskFilter {
  const item = subjectFilter(filter, subject);
  const rest = item.values.filter((other) => !sameChoice(subject, other, value));
  return setSubject(filter, { ...item, values: on ? [...rest, value] : rest });
}

export type FilterOperator = "is" | "any" | "all" | "not";

const takesSeveral = (subject: FilterSubject, fields: readonly TeamField[]) =>
  subject === "labels" || fieldOf(subject, fields)?.kind === "multiselect";

export function operatorsFor(
  item: SubjectFilter,
  fields: readonly TeamField[],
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

export function operatorOf(item: SubjectFilter, fields: readonly TeamField[]): FilterOperator {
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

/** What a fact is narrowed to, in words: "High", or "3 labels". */
export function filterWords(item: SubjectFilter, from: FilterFrom) {
  const words = filterOptions(item.subject, from)
    .filter((option) => choicePicked(item, option.value))
    .map((option) => option.label);
  if (item.condition) words.push(conditionWords(item.condition));
  return words.length <= 2 ? words.join(", ") : `${words.length} picked`;
}

/** A name for a view that keeps this filter. */
export function filterName(filter: TaskFilter, from: FilterFrom) {
  const words = filter.subjects.map((item) => {
    const said = filterWords(item, from);
    return item.negated ? `Not ${said}` : said;
  });
  return (words.join(", ") || filter.query.trim()).slice(0, 60);
}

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
