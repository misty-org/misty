export type TaskStatus = "backlog" | "todo" | "in_progress" | "in_review" | "done" | "canceled";
export type TaskPriority = "none" | "low" | "medium" | "high" | "urgent";

export const openStatuses: TaskStatus[] = ["in_progress", "in_review", "todo", "backlog"];
export const boardStatuses: TaskStatus[] = ["todo", "in_progress", "in_review", "done"];
export const allStatuses: TaskStatus[] = [
  "backlog",
  "todo",
  "in_progress",
  "in_review",
  "done",
  "canceled",
];
export const allPriorities: TaskPriority[] = ["urgent", "high", "medium", "low", "none"];

export const statusNames: Record<TaskStatus, string> = {
  backlog: "Backlog",
  todo: "Todo",
  in_progress: "In progress",
  in_review: "In review",
  done: "Done",
  canceled: "Canceled",
};

export const priorityNames: Record<TaskPriority, string> = {
  urgent: "Urgent",
  high: "High",
  medium: "Medium",
  low: "Low",
  none: "No priority",
};

export interface TaskPullRequest {
  repo: string;
  number: number;
  url: string;
  title: string;
  state: "open" | "merged" | "closed";
  draft: boolean;
  branch: string;
  author_login: string;
  closes: boolean;
  merged_at?: string;
}

export interface SpaceTask {
  id: string;
  space_id: string;
  project_id: string;
  number: number;
  key: string;
  title: string;
  description: string;
  status: TaskStatus;
  priority: TaskPriority;
  rank: string;
  assignee_user_id?: string;
  assignee_agent_id?: string;
  agent_thread_id?: string;
  column_id?: string;
  recurrence?: TaskRecurrence;
  fields: Record<string, string>;
  start_on?: string;
  due_on?: string;
  parent_task_id?: string;
  created_by_user_id?: string;
  created_by_agent_id?: string;
  label_ids: string[];
  subtask_count: number;
  subtasks_done: number;
  pull_requests: TaskPullRequest[];
  can_manage: boolean;
  revision: number;
  completed_at?: string;
  archived_at?: string;
  created_at: string;
  updated_at: string;
}

export interface SpaceProject {
  id: string;
  space_id: string;
  name: string;
  key: string;
  description: string;
  position: number;
  github_repo: string;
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
}

export interface TaskComment {
  id: string;
  task_id: string;
  author_user_id?: string;
  author_agent_id?: string;
  body: string;
  can_edit: boolean;
  edited_at?: string;
  created_at: string;
}

export interface TaskActivity {
  id: number;
  actor_user_id?: string;
  actor_agent_id?: string;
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
  assignee_agent_id?: string;
}

export type TaskRelationKind = "blocks" | "blocked_by" | "related";

export interface TaskRelation {
  id: string;
  kind: "blocks" | "related";
  direction: "out" | "in";
  task: TaskSummary;
  created_at: string;
}

export function relationKind(relation: TaskRelation): TaskRelationKind {
  if (relation.kind === "related") return "related";
  return relation.direction === "out" ? "blocks" : "blocked_by";
}

export interface TaskLink {
  id: string;
  url: string;
  title: string;
  created_by_user_id?: string;
  created_by_agent_id?: string;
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
  time_entries: TaskTimeEntry[];
}

export interface TaskTimeEntry {
  id: string;
  user_id?: string;
  started_at: string;
  ended_at?: string;
  note: string;
}

export interface TaskRecurrence {
  frequency: "daily" | "weekly" | "monthly" | "yearly";
  interval: number;
  weekdays?: number[];
  time_zone?: string;
}

export type ColumnKind = "todo" | "in_progress" | "in_review" | "done";

export interface ProjectColumn {
  id: string;
  name: string;
  kind: ColumnKind;
  position: number;
}

export type FieldKind = "text" | "number" | "date" | "select" | "multiselect" | "checkbox";

export interface ProjectField {
  id: string;
  name: string;
  kind: FieldKind;
  options: string[];
  hidden_options: string[];
  required: boolean;
  default_value: string;
  position: number;
}

export interface ProjectRule {
  event: "pr_opened" | "pr_merged";
  column_id: string;
}

export type ProjectAccess = "everyone" | "picked";

export interface ProjectSetup {
  project_id: string;
  icon: string;
  include_subtasks: boolean;
  issue_sync?: boolean;
  issue_sync_since?: string;
  access?: ProjectAccess;
  members?: string[];
  columns: ProjectColumn[];
  fields: ProjectField[];
  rules: ProjectRule[];
}

export const defaultColumns: ProjectColumn[] = [
  { id: "", name: "Todo", kind: "todo", position: 0 },
  { id: "", name: "In progress", kind: "in_progress", position: 1 },
  { id: "", name: "In review", kind: "in_review", position: 2 },
  { id: "", name: "Done", kind: "done", position: 3 },
];

export function taskColumn(
  task: SpaceTask,
  setup: ProjectSetup | undefined,
): ProjectColumn | undefined {
  const columns = setup?.columns ?? defaultColumns;
  return (
    (task.column_id ? columns.find((column) => column.id === task.column_id) : undefined) ??
    columns.find((column) => column.kind === task.status)
  );
}

export interface TaskChange {
  project_id?: string;
  title?: string;
  description?: string;
  status?: TaskStatus;
  priority?: TaskPriority;
  assignee_user_id?: string;
  assignee_agent_id?: string;
  agent_thread_id?: string;
  column_id?: string;
  recurrence?: TaskRecurrence | null;
  fields?: Record<string, string>;
  start_on?: string;
  due_on?: string;
  parent_task_id?: string;
  label_ids?: string[];
  after?: string;
  archived?: boolean;
  as_agent?: string;
  revision?: number;
}

export function taskIsOpen(task: SpaceTask): boolean {
  return task.status !== "done" && task.status !== "canceled";
}

export interface TaskFeedItem {
  id: string;
  kind: string;
  task: TaskSummary;
  actor_user_id?: string;
  actor_agent_id?: string;
  actor_github?: string;
  data?: Record<string, unknown>;
  body?: string;
  created_at: string;
}
