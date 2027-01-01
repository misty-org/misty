import type { SpaceRequest } from "@misty/live/spaces/spaceRequest";
import type {
  InboxItem,
  ProjectChange,
  ProjectDetail,
  ProjectHealth,
  ProjectUpdate,
  SavedView,
  SavedViewChange,
  SpaceProject,
  SpaceProjectWorkflow,
  SpaceProjectWorkflowChange,
  TaskFavorite,
  TaskResource,
  TeamCycle,
  TeamCycleChange,
  TeamCycleDay,
} from "./projectTypes";

const space = (spaceId: string) => `/spaces/${encodeURIComponent(spaceId)}`;
const json = (method: string, body: unknown) => ({ method, body: JSON.stringify(body) });

/** What the server is asked about projects, cycles, saved views, favorites and the inbox. */
export const createProjectsAPI = (spaceRequest: SpaceRequest) => ({
  projects: (spaceId: string) =>
    spaceRequest<{ projects: SpaceProject[] }>(`${space(spaceId)}/projects`),
  project: (spaceId: string, projectId: string) =>
    spaceRequest<ProjectDetail>(`${space(spaceId)}/projects/${encodeURIComponent(projectId)}`),
  createProject: (spaceId: string, input: ProjectChange & { name: string; team_ids: string[] }) =>
    spaceRequest<SpaceProject>(`${space(spaceId)}/projects`, json("POST", input)),
  updateProject: (spaceId: string, projectId: string, change: ProjectChange) =>
    spaceRequest<SpaceProject>(
      `${space(spaceId)}/projects/${encodeURIComponent(projectId)}`,
      json("PATCH", change),
    ),
  deleteProject: (spaceId: string, projectId: string) =>
    spaceRequest<void>(`${space(spaceId)}/projects/${encodeURIComponent(projectId)}`, {
      method: "DELETE",
    }),
  projectWorkflows: (spaceId: string, projectId: string) =>
    spaceRequest<{ workflows: SpaceProjectWorkflow[] }>(
      `${space(spaceId)}/projects/${encodeURIComponent(projectId)}/workflows`,
    ),
  createProjectWorkflow: (
    spaceId: string,
    projectId: string,
    input: SpaceProjectWorkflowChange & { name: string },
  ) =>
    spaceRequest<SpaceProjectWorkflow>(
      `${space(spaceId)}/projects/${encodeURIComponent(projectId)}/workflows`,
      json("POST", input),
    ),
  updateProjectWorkflow: (
    spaceId: string,
    projectId: string,
    workflowId: string,
    input: SpaceProjectWorkflowChange,
  ) =>
    spaceRequest<SpaceProjectWorkflow>(
      `${space(spaceId)}/projects/${encodeURIComponent(projectId)}/workflows/${encodeURIComponent(workflowId)}`,
      json("PATCH", input),
    ),
  deleteProjectWorkflow: (spaceId: string, projectId: string, workflowId: string) =>
    spaceRequest<void>(
      `${space(spaceId)}/projects/${encodeURIComponent(projectId)}/workflows/${encodeURIComponent(workflowId)}`,
      { method: "DELETE" },
    ),
  projectUpdates: (spaceId: string) =>
    spaceRequest<{ updates: ProjectUpdate[] }>(`${space(spaceId)}/project-updates`),
  writeProjectUpdate: (
    spaceId: string,
    projectId: string,
    input: { health: ProjectHealth; body: string },
  ) =>
    spaceRequest<ProjectUpdate>(
      `${space(spaceId)}/projects/${encodeURIComponent(projectId)}/updates`,
      json("POST", input),
    ),
  editProjectUpdate: (
    spaceId: string,
    updateId: string,
    input: { health?: ProjectHealth; body?: string },
  ) =>
    spaceRequest<ProjectUpdate>(
      `${space(spaceId)}/project-updates/${encodeURIComponent(updateId)}`,
      json("PATCH", input),
    ),
  deleteProjectUpdate: (spaceId: string, updateId: string) =>
    spaceRequest<void>(`${space(spaceId)}/project-updates/${encodeURIComponent(updateId)}`, {
      method: "DELETE",
    }),
  taskResources: (spaceId: string) =>
    spaceRequest<{ resources: TaskResource[] }>(`${space(spaceId)}/task-resources`),
  addTaskResource: (
    spaceId: string,
    input: { team_id?: string; project_id?: string; url: string; title: string },
  ) => spaceRequest<TaskResource>(`${space(spaceId)}/task-resources`, json("POST", input)),
  removeTaskResource: (spaceId: string, resourceId: string) =>
    spaceRequest<void>(`${space(spaceId)}/task-resources/${encodeURIComponent(resourceId)}`, {
      method: "DELETE",
    }),
  cycles: (spaceId: string) =>
    spaceRequest<{ cycles: TeamCycle[] }>(`${space(spaceId)}/team-cycles`),
  updateCycle: (spaceId: string, cycleId: string, change: TeamCycleChange) =>
    spaceRequest<TeamCycle>(
      `${space(spaceId)}/team-cycles/${encodeURIComponent(cycleId)}`,
      json("PATCH", change),
    ),
  cycleDays: (spaceId: string, cycleId: string) =>
    spaceRequest<{ days: TeamCycleDay[] }>(
      `${space(spaceId)}/team-cycles/${encodeURIComponent(cycleId)}/days`,
    ),
  views: (spaceId: string) => spaceRequest<{ views: SavedView[] }>(`${space(spaceId)}/task-views`),
  createView: (
    spaceId: string,
    input: SavedViewChange & {
      name: string;
      kind: SavedView["kind"];
      team_id?: string;
      project_id?: string;
    },
  ) => spaceRequest<SavedView>(`${space(spaceId)}/task-views`, json("POST", input)),
  updateView: (spaceId: string, viewId: string, change: SavedViewChange) =>
    spaceRequest<SavedView>(
      `${space(spaceId)}/task-views/${encodeURIComponent(viewId)}`,
      json("PATCH", change),
    ),
  deleteView: (spaceId: string, viewId: string) =>
    spaceRequest<void>(`${space(spaceId)}/task-views/${encodeURIComponent(viewId)}`, {
      method: "DELETE",
    }),
  favorites: (spaceId: string) =>
    spaceRequest<{ favorites: TaskFavorite[] }>(`${space(spaceId)}/task-favorites`),
  setFavorites: (spaceId: string, favorites: readonly TaskFavorite[]) =>
    spaceRequest<{ favorites: TaskFavorite[] }>(
      `${space(spaceId)}/task-favorites`,
      json("PUT", { favorites }),
    ),
  inbox: (spaceId: string) => spaceRequest<{ items: InboxItem[] }>(`${space(spaceId)}/task-inbox`),
  updateInboxItem: (
    spaceId: string,
    itemId: string,
    change: { read?: boolean; snoozed_until?: string | null },
  ) =>
    spaceRequest<void>(
      `${space(spaceId)}/task-inbox/${encodeURIComponent(itemId)}`,
      json("PATCH", change),
    ),
  deleteInboxItem: (spaceId: string, itemId: string) =>
    spaceRequest<void>(`${space(spaceId)}/task-inbox/${encodeURIComponent(itemId)}`, {
      method: "DELETE",
    }),
  restoreInbox: (spaceId: string, ids: string[]) =>
    spaceRequest<void>(`${space(spaceId)}/task-inbox/restore`, {
      method: "POST",
      body: JSON.stringify({ ids }),
    }),
  readInbox: (spaceId: string) =>
    spaceRequest<void>(`${space(spaceId)}/task-inbox/read`, { method: "POST" }),
  clearInbox: (spaceId: string, all = false) =>
    spaceRequest<void>(`${space(spaceId)}/task-inbox${all ? "?scope=all" : ""}`, {
      method: "DELETE",
    }),
  subscriptions: (spaceId: string) =>
    spaceRequest<{ task_ids: string[] }>(`${space(spaceId)}/task-subscriptions`),
  subscribe: (spaceId: string, taskId: string, subscribed: boolean, userId?: string) =>
    spaceRequest<{ subscriber_ids: string[] }>(
      `${space(spaceId)}/tasks/${encodeURIComponent(taskId)}/subscription`,
      json("PUT", { subscribed, ...(userId ? { user_id: userId } : {}) }),
    ),
  remindOf: (spaceId: string, taskId: string, until: string) =>
    spaceRequest<void>(
      `${space(spaceId)}/tasks/${encodeURIComponent(taskId)}/reminder`,
      json("PUT", { until }),
    ),
});
