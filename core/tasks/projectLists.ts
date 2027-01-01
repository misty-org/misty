import { taskPriorities, taskPriorityName } from "@misty-ui/shared/tasks";
import { projectIsOpen, type SpaceProject } from "./projectTypes";
import {
  healthNames,
  projectHealths,
  projectShare,
  projectStatuses,
  projectStatusNames,
} from "./projectWords";
import type { SpaceTeam } from "./taskTypes";

export type ProjectLayout = "list" | "board" | "timeline";
export type ProjectGrouping = "none" | "status" | "health" | "lead" | "priority" | "team";
export type ProjectSortField =
  | "manual"
  | "name"
  | "status"
  | "priority"
  | "target"
  | "progress"
  | "created"
  | "updated";
export type ProjectShown =
  | "priority"
  | "milestone"
  | "health"
  | "lead"
  | "members"
  | "start"
  | "target"
  | "tasks"
  | "team"
  | "summary"
  | "created"
  | "updated";
export type ProjectSubject = "status" | "health" | "lead" | "member" | "priority" | "team";

/** How a list of projects looks and what it leaves out, as a saved view holds it. */
export interface ProjectLook {
  layout: ProjectLayout;
  groupBy: ProjectGrouping;
  sort: { field: ProjectSortField; descending: boolean };
  hidden: ProjectShown[];
  /** Lists finished and canceled ones too. */
  closed: boolean;
  /** Any of the values of each. */
  only: Partial<Record<ProjectSubject, string[]>>;
}

export const defaultProjectLook: ProjectLook = {
  layout: "list",
  groupBy: "status",
  sort: { field: "manual", descending: false },
  hidden: ["team", "summary", "members", "start", "created", "updated"],
  closed: false,
  only: {},
};

export const projectLayoutNames: Record<ProjectLayout, string> = {
  list: "List",
  board: "Board",
  timeline: "Timeline",
};
export const projectGroupingNames: Record<ProjectGrouping, string> = {
  status: "Status",
  health: "Health",
  lead: "Lead",
  priority: "Priority",
  team: "Team",
  none: "Nothing",
};
export const projectSortNames: Record<ProjectSortField, string> = {
  manual: "Manual",
  name: "Name",
  status: "Status",
  priority: "Priority",
  target: "Target date",
  progress: "Progress",
  created: "Created",
  updated: "Updated",
};
export const projectShownNames: Record<ProjectShown, string> = {
  priority: "Priority",
  milestone: "Milestone",
  health: "Health",
  lead: "Lead",
  members: "Members",
  start: "Start date",
  target: "Target date",
  tasks: "Tasks",
  team: "Team",
  summary: "Summary",
  created: "Created",
  updated: "Updated",
};
const subjects: readonly string[] = [
  "status",
  "health",
  "lead",
  "member",
  "priority",
  "team",
] satisfies ProjectSubject[];

const isRecord = (value: unknown): value is Record<string, unknown> =>
  Boolean(value) && typeof value === "object" && !Array.isArray(value);
const words = (value: unknown) =>
  Array.isArray(value) ? value.filter((item): item is string => typeof item === "string") : [];

/** A look as it was kept, with anything that isn't known left as it starts. */
export function readProjectLook(stored: unknown): Partial<ProjectLook> {
  if (!isRecord(stored)) return {};
  const look: Partial<ProjectLook> = {};
  const { layout, groupBy, sort, hidden, closed, only } = stored;
  if (typeof layout === "string" && Object.hasOwn(projectLayoutNames, layout))
    look.layout = layout as ProjectLayout;
  if (typeof groupBy === "string" && Object.hasOwn(projectGroupingNames, groupBy))
    look.groupBy = groupBy as ProjectGrouping;
  if (
    isRecord(sort) &&
    typeof sort.field === "string" &&
    Object.hasOwn(projectSortNames, sort.field)
  )
    look.sort = { field: sort.field as ProjectSortField, descending: sort.descending === true };
  if (Array.isArray(hidden))
    look.hidden = words(hidden).filter((item): item is ProjectShown =>
      Object.hasOwn(projectShownNames, item),
    );
  if (typeof closed === "boolean") look.closed = closed;
  if (isRecord(only))
    look.only = Object.fromEntries(
      Object.entries(only)
        .filter(([subject]) => subjects.includes(subject))
        .map(([subject, values]) => [subject, words(values)]),
    );
  return look;
}

/** What each subject of a project is. A project can be several teams' at once. */
function projectValues(project: SpaceProject, subject: ProjectSubject): string[] {
  switch (subject) {
    case "status":
      return [project.status];
    case "priority":
      return [project.priority];
    case "health":
      return [project.health ?? "none"];
    case "lead":
      return [project.lead_user_id ?? "none"];
    case "member":
      return project.member_ids;
    case "team":
      return project.team_ids;
  }
}

const orderOf: Record<ProjectSortField, (project: SpaceProject) => string | number> = {
  manual: (project) => project.position,
  name: (project) => project.name.toLocaleLowerCase(),
  status: (project) => projectStatuses.indexOf(project.status),
  priority: (project) => taskPriorities.indexOf(project.priority),
  // One without a date comes after every one that has one.
  target: (project) => project.target_on ?? "9999",
  progress: projectShare,
  created: (project) => project.created_at,
  updated: (project) => project.updated_at,
};

export function sortProjects(projects: readonly SpaceProject[], sort: ProjectLook["sort"]) {
  const order = orderOf[sort.field];
  const turn = sort.descending ? -1 : 1;
  return [...projects].sort((a, b) => {
    const [first, second] = [order(a), order(b)];
    if (first === second) return a.position - b.position || a.id.localeCompare(b.id);
    return first < second ? -turn : turn;
  });
}

export const projectsShown = (projects: readonly SpaceProject[], look: ProjectLook) =>
  sortProjects(
    projects.filter(
      (project) =>
        (look.closed ||
          projectIsOpen(project) ||
          Boolean(look.only.status?.includes(project.status))) &&
        (Object.entries(look.only) as [ProjectSubject, string[]][]).every(
          ([subject, values]) =>
            !values.length ||
            projectValues(project, subject).some((value) => values.includes(value)),
        ),
    ),
    look.sort,
  );

export interface ProjectGroup {
  key: string;
  title: string;
  projects: SpaceProject[];
  /** What it holds, for what is drawn before its name and for one that is dropped in it. */
  subject?: ProjectSubject;
  value?: string;
}

/** What can be picked for a subject of a project, by name. */
export function projectChoices(
  subject: ProjectSubject,
  from: {
    teams: readonly Pick<SpaceTeam, "id" | "name">[];
    members: readonly { user_id: string; name: string }[];
  },
): { value: string; label: string }[] {
  switch (subject) {
    case "status":
      return projectStatuses.map((value) => ({ value, label: projectStatusNames[value] }));
    case "priority":
      return taskPriorities.map((value) => ({ value, label: taskPriorityName(value) }));
    case "health":
      return [
        ...projectHealths.map((value) => ({ value, label: healthNames[value] })),
        { value: "none", label: "No updates" },
      ];
    case "lead":
      return [
        ...from.members.map(({ user_id, name }) => ({ value: user_id, label: name })),
        { value: "none", label: "No lead" },
      ];
    case "member":
      return from.members.map(({ user_id, name }) => ({ value: user_id, label: name }));
    case "team":
      return from.teams.map(({ id, name }) => ({ value: id, label: name }));
  }
}

export function projectGroups(
  projects: readonly SpaceProject[],
  groupBy: ProjectGrouping,
  from: Parameters<typeof projectChoices>[1],
): ProjectGroup[] {
  if (groupBy === "none") return [{ key: "all", title: "Projects", projects: [...projects] }];
  return projectChoices(groupBy, from).map(({ value, label }) => ({
    key: `${groupBy}:${value}`,
    title: label,
    subject: groupBy,
    value,
    projects: projects.filter((project) => projectValues(project, groupBy).includes(value)),
  }));
}
