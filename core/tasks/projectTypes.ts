import type { TaskPriority, TaskSummary } from "./taskTypes";

export type ProjectStatus = "backlog" | "planned" | "in_progress" | "completed" | "canceled";

export type ProjectHealth = "on_track" | "at_risk" | "off_track";

export interface ProjectMilestone {
  id: string;
  name: string;
  description: string;
  target_on?: string;
}

/** A piece of work with an end that one or more teams share. */
export interface SpaceProject {
  id: string;
  space_id: string;
  name: string;
  summary: string;
  icon: string;
  tone: number;
  status: ProjectStatus;
  priority: TaskPriority;
  lead_user_id?: string;
  member_ids: string[];
  team_ids: string[];
  repository_url?: string;
  repository_default_branch?: string;
  start_on?: string;
  target_on?: string;
  position: number;
  milestones: ProjectMilestone[];
  /** What its newest update said. */
  health?: ProjectHealth;
  health_at?: string;
  task_count: number;
  started_count: number;
  done_count: number;
  created_by_user_id?: string;
  can_manage: boolean;
  revision: number;
  completed_at?: string;
  archived_at?: string;
  created_at: string;
  updated_at: string;
}

export interface ProjectUpdate {
  id: string;
  project_id: string;
  author_user_id?: string;
  health: ProjectHealth;
  body: string;
  can_edit: boolean;
  edited_at?: string;
  created_at: string;
}

/** A link pinned to a Space's home, a team's home or a project. */
export interface TaskResource {
  id: string;
  team_id?: string;
  project_id?: string;
  url: string;
  title: string;
  created_by_user_id?: string;
  created_at: string;
}

export interface ProjectDetail {
  project: SpaceProject;
  description: string;
  updates: ProjectUpdate[];
  resources: TaskResource[];
}

/** A sanitized workflow definition shared on a Space Project; runs and secrets stay local. */
export interface SpaceProjectWorkflow {
  id: string;
  space_id: string;
  project_id: string;
  name: string;
  description: string;
  definition_json: Record<string, unknown>;
  revision: number;
  created_by_user_id?: string;
  updated_by_user_id?: string;
  can_manage: boolean;
  created_at: string;
  updated_at: string;
}

export interface SpaceProjectWorkflowChange {
  name?: string;
  description?: string;
  definition_json?: Record<string, unknown>;
  revision?: number;
}

export interface ProjectChange {
  name?: string;
  summary?: string;
  description?: string;
  icon?: string;
  tone?: number;
  status?: ProjectStatus;
  priority?: TaskPriority;
  lead_user_id?: string;
  member_ids?: string[];
  team_ids?: string[];
  repository_url?: string;
  repository_default_branch?: string;
  start_on?: string;
  target_on?: string;
  /** A milestone without an id is a new one. */
  milestones?: (Omit<ProjectMilestone, "id"> & { id?: string })[];
  archived?: boolean;
  revision?: number;
}

/** One stretch of weeks a team plans its work in. */
export interface TeamCycle {
  id: string;
  team_id: string;
  number: number;
  name: string;
  description?: string;
  starts_on: string;
  ends_on: string;
  task_count: number;
  started_count: number;
  done_count: number;
  completed_at?: string;
}

/** How a cycle stood when a day was over. */
export interface TeamCycleDay {
  day: string;
  tasks: number;
  started: number;
  done: number;
}

export interface TeamCycleChange {
  name?: string;
  description?: string;
  /** Moves the cycles after it along. */
  ends_on?: string;
}

/** A saved way to look at tasks or projects. The apps decide what its config holds. */
export interface SavedView {
  id: string;
  space_id: string;
  team_id?: string;
  project_id?: string;
  owner_user_id: string;
  shared: boolean;
  kind: "tasks" | "projects";
  name: string;
  description: string;
  icon: string;
  tone: number;
  config: Record<string, unknown>;
  position: number;
  can_manage: boolean;
  revision: number;
  created_at: string;
  updated_at: string;
}

export interface SavedViewChange {
  shared?: boolean;
  name?: string;
  description?: string;
  icon?: string;
  tone?: number;
  config?: Record<string, unknown>;
  position?: number;
  revision?: number;
}

export type FavoriteKind = "task" | "project" | "view" | "team" | "cycle" | "label";

export interface TaskFavorite {
  kind: FavoriteKind;
  target_id: string;
}

export type InboxKind =
  | "assigned"
  | "mention"
  | "comment"
  | "status"
  | "reaction"
  | "reminder"
  | "due"
  | "project_lead"
  | "project_update";

/** The newest news about one task or one project. */
export interface InboxItem {
  id: string;
  space_id: string;
  kind: InboxKind;
  task?: TaskSummary;
  project_id?: string;
  actor_user_id?: string;
  data: Record<string, unknown>;
  /** How many things happened since it was read. */
  news: number;
  at: string;
  read_at?: string;
  snoozed_until?: string;
}

export function projectIsOpen(project: Pick<SpaceProject, "status">): boolean {
  return project.status !== "completed" && project.status !== "canceled";
}
