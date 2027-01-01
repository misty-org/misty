export type TaskStatus =
  | "triage"
  | "backlog"
  | "todo"
  | "in_progress"
  | "in_review"
  | "done"
  | "canceled";
export type TaskPriority = "none" | "low" | "medium" | "high" | "urgent";

/** The most letters a label, a field or a template can be called by. */
export const shortNameLimit = 40;

export interface SpaceTask {
  id: string;
  space_id: string;
  team_id: string;
  number: number;
  key: string;
  title: string;
  description: string;
  status: TaskStatus;
  priority: TaskPriority;
  rank: string;
  assignee_user_id?: string;
  column_id?: string;
  recurrence?: TaskRecurrence;
  fields: Record<string, string>;
  start_on?: string;
  due_on?: string;
  parent_task_id?: string;
  created_by_user_id?: string;
  label_ids: string[];
  subtask_count: number;
  subtasks_done: number;
  /** How many open tasks hold it up, and how many wait for it. */
  blocked_by_count?: number;
  blocks_count?: number;
  can_manage: boolean;
  revision: number;
  completed_at?: string;
  archived_at?: string;
  created_at: string;
  updated_at: string;
  /** The project it is part of, with its milestone, and the cycle it is planned for. */
  project_id?: string;
  milestone_id?: string;
  cycle_id?: string;
  /** How much work it is, in points. */
  estimate?: number;
}

/** A group of people in a Space with their own tasks. Its key starts each task's key. */
export interface SpaceTeam {
  id: string;
  space_id: string;
  name: string;
  key: string;
  description: string;
  repository_url?: string;
  repository_default_branch?: string;
  position: number;
  owner_user_id: string;
  /** Empty for someone who can see the team but hasn't joined it. */
  role: "admin" | "member" | "";
  /** Only its members can see it. */
  private: boolean;
  /** Everyone who joins the Space joins it. */
  is_default: boolean;
  member_count: number;
  task_count: number;
  done_count: number;
  can_manage: boolean;
  revision: number;
  archived_at?: string;
  created_at: string;
  updated_at: string;
}

export interface TaskLabel {
  id: string;
  space_id: string;
  name: string;
  tone: number;
  position: number;
  description?: string;
  /** The labels it is one of. A task has one label of a group at most. */
  group?: string;
}

/** What a task's description said until someone changed it. */
export interface TaskText {
  id: number;
  actor_user_id?: string;
  description: string;
  created_at: string;
}

export interface TaskComment {
  id: string;
  task_id: string;
  author_user_id?: string;
  body: string;
  can_edit: boolean;
  edited_at?: string;
  created_at: string;
  /** The comment it answers. */
  parent_id?: string;
  resolved_at?: string;
  resolved_by_user_id?: string;
  reactions?: TaskReaction[];
}

interface TaskReaction {
  emoji: string;
  user_ids: string[];
}

export interface TaskActivity {
  id: number;
  actor_user_id?: string;
  actor_github?: string;
  kind: string;
  data: Record<string, unknown>;
  created_at: string;
}

export interface TaskSummary {
  id: string;
  key: string;
  title: string;
  status: TaskStatus;
  priority: TaskPriority;
  assignee_user_id?: string;
}

export type TaskRelationKind = "blocks" | "blocked_by" | "related" | "duplicate" | "duplicated_by";

export interface TaskRelation {
  id: string;
  kind: "blocks" | "related" | "duplicate";
  direction: "out" | "in";
  task: TaskSummary;
  created_at: string;
}

export function relationKind(relation: TaskRelation): TaskRelationKind {
  if (relation.kind === "related") return "related";
  if (relation.kind === "duplicate")
    return relation.direction === "out" ? "duplicate" : "duplicated_by";
  return relation.direction === "out" ? "blocks" : "blocked_by";
}

export interface TaskLink {
  id: string;
  url: string;
  title: string;
  created_by_user_id?: string;
  created_at: string;
}

export interface TaskAttachment {
  id: string;
  name: string;
  mime_type: string;
  byte_size: number;
  uploader_user_id: string;
  created_at: string;
}

export interface TaskDetail {
  task: SpaceTask;
  subtasks: SpaceTask[];
  comments: TaskComment[];
  activity: TaskActivity[];
  relations: TaskRelation[];
  links: TaskLink[];
  attachments: TaskAttachment[];
  ancestors: TaskSummary[];
  /** Who hears about it. */
  subscriber_ids: string[];
}

export interface TaskRecurrence {
  frequency: "daily" | "weekly" | "monthly" | "yearly";
  interval: number;
  weekdays?: number[];
  time_zone?: string;
}

export type ColumnKind = "todo" | "in_progress" | "in_review" | "done";

export interface TeamColumn {
  id: string;
  name: string;
  kind: ColumnKind;
  position: number;
}

export type FieldKind = "text" | "number" | "date" | "select" | "multiselect" | "checkbox";

export interface TeamField {
  id: string;
  name: string;
  kind: FieldKind;
  options: string[];
  hidden_options: string[];
  required: boolean;
  default_value: string;
  position: number;
}

/** How a team measures work. Empty when it doesn't. */
export type EstimateScale = "" | "points" | "linear" | "sizes";

export interface TeamSetup {
  team_id: string;
  icon: string;
  tone: number;
  /** New tasks from people outside the team wait here to be looked at. */
  triage: boolean;
  /** A task needs a priority before it leaves triage. */
  triage_priority?: boolean;
  estimates: EstimateScale;
  /** How long a cycle is. 0 when the team doesn't use them. */
  cycle_weeks: number;
  cycle_weekday: number;
  /** Tasks that are started, or finished, outside a cycle join the current one. */
  cycle_started?: boolean;
  cycle_done?: boolean;
  /** Cancels an open task nobody touched for so many months, and archives a closed one. 0 is never. */
  close_after_months?: number;
  archive_after_months?: number;
  /** A task is done once its last subtask is, and its subtasks are done with it. */
  close_parents?: boolean;
  close_subtasks?: boolean;
  time_zone: string;
  include_subtasks: boolean;
  columns: TeamColumn[];
  fields: TeamField[];
  templates?: TaskTemplate[];
}

export interface TaskTemplate {
  id: string;
  name: string;
  title: string;
  description: string;
  priority: TaskPriority;
  label_ids: string[];
  fields: Record<string, string>;
  position: number;
}

export const defaultColumns: TeamColumn[] = [
  { id: "", name: "Todo", kind: "todo", position: 0 },
  { id: "", name: "In progress", kind: "in_progress", position: 1 },
  { id: "", name: "In review", kind: "in_review", position: 2 },
  { id: "", name: "Done", kind: "done", position: 3 },
];

/** What says which column a task is in. */
export type TaskPlace = Pick<SpaceTask, "status" | "column_id">;

export function taskColumn(task: TaskPlace, setup: TeamSetup | undefined): TeamColumn | undefined {
  const columns = setup?.columns ?? defaultColumns;
  return (
    (task.column_id ? columns.find((column) => column.id === task.column_id) : undefined) ??
    columns.find((column) => column.kind === task.status)
  );
}

/** Whose tasks a list is of, where it isn't the whole Space's. */
export interface TaskWithin {
  team?: string;
  project?: string;
  cycle?: string;
}

export interface TaskChange {
  team_id?: string;
  title?: string;
  description?: string;
  status?: TaskStatus;
  priority?: TaskPriority;
  assignee_user_id?: string;
  column_id?: string;
  recurrence?: TaskRecurrence | null;
  fields?: Record<string, string>;
  start_on?: string;
  due_on?: string;
  parent_task_id?: string;
  label_ids?: string[];
  after?: string;
  archived?: boolean;
  revision?: number;
  project_id?: string;
  milestone_id?: string;
  cycle_id?: string;
  estimate?: number | null;
}

export function taskIsOpen(task: Pick<SpaceTask, "status">): boolean {
  return task.status !== "done" && task.status !== "canceled";
}

export type TeamRole = "admin" | "member";

export interface TeamMember {
  user_id: string;
  role: TeamRole;
  created_at: string;
}
