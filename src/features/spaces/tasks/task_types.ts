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

export interface TaskDetail {
  task: SpaceTask;
  subtasks: SpaceTask[];
  comments: TaskComment[];
  activity: TaskActivity[];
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
