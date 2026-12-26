import type { ProjectHealth, ProjectStatus, SpaceProject } from "./project_types";
import type { TaskStatus } from "./task_types";
import { shareOf } from "./cycles";

export const projectStatuses: readonly ProjectStatus[] = [
  "in_progress",
  "planned",
  "backlog",
  "completed",
  "canceled",
];
export const projectStatusNames: Record<ProjectStatus, string> = {
  backlog: "Backlog",
  planned: "Planned",
  in_progress: "In progress",
  completed: "Completed",
  canceled: "Canceled",
};
/** Where a project stands is drawn as the same step of a task is. */
export const projectStatusMarks: Record<ProjectStatus, TaskStatus> = {
  backlog: "backlog",
  planned: "todo",
  in_progress: "in_progress",
  completed: "done",
  canceled: "canceled",
};

export const projectHealths: readonly ProjectHealth[] = ["on_track", "at_risk", "off_track"];
export const healthNames: Record<ProjectHealth, string> = {
  on_track: "On track",
  at_risk: "At risk",
  off_track: "Off track",
};

export const projectShare = (project: Pick<SpaceProject, "done_count" | "task_count">) =>
  shareOf(project.done_count, project.task_count);
