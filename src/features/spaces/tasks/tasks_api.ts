import { spaceRequest } from "../api/api";
import type {
  SpaceProject,
  SpaceTask,
  TaskChange,
  TaskComment,
  TaskDetail,
  TaskLabel,
} from "./task_types";

const space = (spaceId: string) => `/spaces/${encodeURIComponent(spaceId)}`;
const json = (method: string, body: unknown) => ({ method, body: JSON.stringify(body) });

export const tasksApi = {
  projects: (spaceId: string) =>
    spaceRequest<{ projects: SpaceProject[] }>(`${space(spaceId)}/projects`),
  createProject: (spaceId: string, input: { github_repo: string; name?: string; key?: string }) =>
    spaceRequest<SpaceProject>(`${space(spaceId)}/projects`, json("POST", input)),
  updateProject: (
    spaceId: string,
    projectId: string,
    input: {
      name?: string;
      key?: string;
      description?: string;
      archived?: boolean;
      position?: number;
    },
  ) =>
    spaceRequest<SpaceProject>(
      `${space(spaceId)}/projects/${encodeURIComponent(projectId)}`,
      json("PATCH", input),
    ),
  deleteProject: (spaceId: string, projectId: string) =>
    spaceRequest(`${space(spaceId)}/projects/${encodeURIComponent(projectId)}`, {
      method: "DELETE",
    }),
  openTasks: (spaceId: string) => spaceRequest<{ tasks: SpaceTask[] }>(`${space(spaceId)}/tasks`),
  closedTasks: (spaceId: string, projectId: string, before?: string) => {
    const query = new URLSearchParams({ scope: "closed" });
    if (projectId) query.set("project", projectId);
    if (before) query.set("before", before);
    return spaceRequest<{ tasks: SpaceTask[]; next?: string }>(`${space(spaceId)}/tasks?${query}`);
  },
  task: (spaceId: string, taskId: string) =>
    spaceRequest<TaskDetail>(`${space(spaceId)}/tasks/${encodeURIComponent(taskId)}`),
  createTask: (spaceId: string, input: TaskChange & { project_id: string; title: string }) =>
    spaceRequest<SpaceTask>(`${space(spaceId)}/tasks`, json("POST", input)),
  updateTask: (spaceId: string, taskId: string, change: TaskChange) =>
    spaceRequest<SpaceTask>(
      `${space(spaceId)}/tasks/${encodeURIComponent(taskId)}`,
      json("PATCH", change),
    ),
  deleteTask: (spaceId: string, taskId: string) =>
    spaceRequest(`${space(spaceId)}/tasks/${encodeURIComponent(taskId)}`, { method: "DELETE" }),
  comment: (spaceId: string, taskId: string, body: string) =>
    spaceRequest<TaskComment>(
      `${space(spaceId)}/tasks/${encodeURIComponent(taskId)}/comments`,
      json("POST", { body }),
    ),
  editComment: (spaceId: string, commentId: string, body: string) =>
    spaceRequest<TaskComment>(
      `${space(spaceId)}/task-comments/${encodeURIComponent(commentId)}`,
      json("PATCH", { body }),
    ),
  deleteComment: (spaceId: string, commentId: string) =>
    spaceRequest(`${space(spaceId)}/task-comments/${encodeURIComponent(commentId)}`, {
      method: "DELETE",
    }),
  labels: (spaceId: string) =>
    spaceRequest<{ labels: TaskLabel[] }>(`${space(spaceId)}/task-labels`),
  createLabel: (spaceId: string, name: string, tone: number) =>
    spaceRequest<TaskLabel>(`${space(spaceId)}/task-labels`, json("POST", { name, tone })),
};
