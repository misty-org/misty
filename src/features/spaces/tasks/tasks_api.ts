import { spaceRequest } from "@/features/spaces/api/api";
import type {
  SpaceProject,
  SpaceTask,
  TaskChange,
  TaskComment,
  TaskDetail,
  ProjectField,
  ProjectRule,
  ProjectMember,
  ProjectRole,
  ProjectRules,
  ProjectSetup,
  TaskFeedItem,
  TaskLabel,
  TaskRelationKind,
} from "./task_types";

const space = (spaceId: string) => `/spaces/${encodeURIComponent(spaceId)}`;
const task = (spaceId: string, taskId: string) =>
  `${space(spaceId)}/tasks/${encodeURIComponent(taskId)}`;
const json = (method: string, body: unknown) => ({ method, body: JSON.stringify(body) });

const projectPath = (spaceId: string, projectId: string) =>
  `${space(spaceId)}/projects/${encodeURIComponent(projectId)}`;

export const tasksAPI = {
  projectMembers: (spaceId: string, projectId: string) =>
    spaceRequest<{ members: ProjectMember[] }>(`${projectPath(spaceId, projectId)}/members`),
  addProjectMember: (spaceId: string, projectId: string, userId: string, role: ProjectRole = "member") =>
    spaceRequest<{ members: ProjectMember[] }>(
      `${projectPath(spaceId, projectId)}/members`,
      json("POST", { user_id: userId, role }),
    ),
  setProjectMemberRole: (spaceId: string, projectId: string, userId: string, role: ProjectRole) =>
    spaceRequest<{ members: ProjectMember[] }>(
      `${projectPath(spaceId, projectId)}/members/${encodeURIComponent(userId)}`,
      json("PATCH", { role }),
    ),
  removeProjectMember: (spaceId: string, projectId: string, userId: string) =>
    spaceRequest<void>(`${projectPath(spaceId, projectId)}/members/${encodeURIComponent(userId)}`, {
      method: "DELETE",
    }),
  projectRules: (spaceId: string, projectId: string) =>
    spaceRequest<ProjectRules>(`${projectPath(spaceId, projectId)}/rules`),
  setProjectRules: (spaceId: string, projectId: string, rules: ProjectRules) =>
    spaceRequest<ProjectRules>(`${projectPath(spaceId, projectId)}/rules`, json("PUT", rules)),
  setProjectMirror: (spaceId: string, projectId: string, mirrorURL: string) =>
    spaceRequest<ProjectRules>(`${projectPath(spaceId, projectId)}/mirror`, json("PUT", { mirror_url: mirrorURL })),
  projects: (spaceId: string) =>
    spaceRequest<{ projects: SpaceProject[] }>(`${space(spaceId)}/projects`),
  createProject: (spaceId: string, input: { name?: string; key?: string }) =>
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
      revision?: number;
    },
  ) =>
    spaceRequest<SpaceProject>(
      `${space(spaceId)}/projects/${encodeURIComponent(projectId)}`,
      json("PATCH", input),
    ),
  reorderProjects: (spaceId: string, projectIds: string[]) =>
    spaceRequest(`${space(spaceId)}/project-order`, json("PUT", { project_ids: projectIds })),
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
  archivedTasks: (spaceId: string, projectId: string) => {
    const query = new URLSearchParams({ scope: "archived" });
    if (projectId) query.set("project", projectId);
    return spaceRequest<{ tasks: SpaceTask[] }>(`${space(spaceId)}/tasks?${query}`);
  },
  updateLabel: (spaceId: string, labelId: string, input: { name?: string; tone?: number }) =>
    spaceRequest<TaskLabel>(
      `${space(spaceId)}/task-labels/${encodeURIComponent(labelId)}`,
      json("PATCH", input),
    ),
  deleteLabel: (spaceId: string, labelId: string) =>
    spaceRequest(`${space(spaceId)}/task-labels/${encodeURIComponent(labelId)}`, {
      method: "DELETE",
    }),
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
  addRelation: (spaceId: string, taskId: string, otherId: string, kind: TaskRelationKind) =>
    spaceRequest<SpaceTask>(
      `${task(spaceId, taskId)}/relations`,
      json("POST", { task_id: otherId, kind }),
    ),
  removeRelation: (spaceId: string, taskId: string, relationId: string) =>
    spaceRequest<SpaceTask>(
      `${task(spaceId, taskId)}/relations/${encodeURIComponent(relationId)}`,
      {
        method: "DELETE",
      },
    ),
  addLink: (spaceId: string, taskId: string, url: string, title: string) =>
    spaceRequest<SpaceTask>(`${task(spaceId, taskId)}/links`, json("POST", { url, title })),
  removeLink: (spaceId: string, taskId: string, linkId: string) =>
    spaceRequest<SpaceTask>(`${task(spaceId, taskId)}/links/${encodeURIComponent(linkId)}`, {
      method: "DELETE",
    }),
  attach: (spaceId: string, taskId: string, attachmentIds: string[]) =>
    spaceRequest<SpaceTask>(
      `${task(spaceId, taskId)}/attachments`,
      json("POST", { attachment_ids: attachmentIds }),
    ),
  detach: (spaceId: string, taskId: string, attachmentId: string) =>
    spaceRequest<SpaceTask>(
      `${task(spaceId, taskId)}/attachments/${encodeURIComponent(attachmentId)}`,
      { method: "DELETE" },
    ),
  move: (spaceId: string, taskId: string, projectId: string, status?: string) =>
    spaceRequest<SpaceTask>(
      `${task(spaceId, taskId)}/move`,
      json("POST", { project_id: projectId, ...(status ? { status } : {}) }),
    ),
  duplicate: (spaceId: string, taskId: string, title?: string) =>
    spaceRequest<SpaceTask>(
      `${task(spaceId, taskId)}/duplicate`,
      json("POST", title ? { title } : {}),
    ),
  setups: (spaceId: string) =>
    spaceRequest<{ setups: ProjectSetup[] }>(`${space(spaceId)}/project-setups`),
  updateSetup: (
    spaceId: string,
    projectId: string,
    input: {
      icon?: string;
      include_subtasks?: boolean;
      columns?: { id: string; name: string; kind: string }[];
      fields?: Omit<ProjectField, "position">[];
      rules?: ProjectRule[];
    },
  ) =>
    spaceRequest<ProjectSetup>(
      `${space(spaceId)}/projects/${encodeURIComponent(projectId)}/setup`,
      json("PATCH", input),
    ),
  startTimer: (spaceId: string, taskId: string) =>
    spaceRequest<SpaceTask>(`${task(spaceId, taskId)}/time`, json("POST", {})),
  stopTimer: (spaceId: string, taskId: string) =>
    spaceRequest<SpaceTask>(`${task(spaceId, taskId)}/time`, json("POST", { stop: true })),
  logTime: (spaceId: string, taskId: string, startedAt: string, endedAt: string, note: string) =>
    spaceRequest<SpaceTask>(
      `${task(spaceId, taskId)}/time`,
      json("POST", { started_at: startedAt, ended_at: endedAt, note }),
    ),
  editTime: (
    spaceId: string,
    taskId: string,
    entryId: string,
    input: { started_at?: string; ended_at?: string; note?: string },
  ) =>
    spaceRequest<SpaceTask>(
      `${task(spaceId, taskId)}/time/${encodeURIComponent(entryId)}`,
      json("PATCH", input),
    ),
  deleteTime: (spaceId: string, taskId: string, entryId: string) =>
    spaceRequest<SpaceTask>(`${task(spaceId, taskId)}/time/${encodeURIComponent(entryId)}`, {
      method: "DELETE",
    }),
  feed: (spaceId: string, mine: boolean, mention?: string) => {
    const query = new URLSearchParams(mine ? { scope: "mine" } : {});
    if (mention) query.set("mention", mention);
    return spaceRequest<{ items: TaskFeedItem[] }>(`${space(spaceId)}/task-feed?${query}`);
  },
  labels: (spaceId: string) =>
    spaceRequest<{ labels: TaskLabel[] }>(`${space(spaceId)}/task-labels`),
  createLabel: (spaceId: string, name: string, tone: number) =>
    spaceRequest<TaskLabel>(`${space(spaceId)}/task-labels`, json("POST", { name, tone })),
};
