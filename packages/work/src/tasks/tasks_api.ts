import type { SpaceRequest } from "../spaces/space_request";
import { createProjectsAPI } from "./projects_api";
import type {
  EstimateScale,
  SpaceTeam,
  SpaceTask,
  TaskChange,
  TaskComment,
  TaskDetail,
  TeamField,
  TeamMember,
  TeamRole,
  TeamSetup,
  TaskFeedItem,
  TaskLabel,
  TaskRelationKind,
  TaskTemplate,
  TaskWithin,
} from "./task_types";

const space = (spaceId: string) => `/spaces/${encodeURIComponent(spaceId)}`;
const task = (spaceId: string, taskId: string) =>
  `${space(spaceId)}/tasks/${encodeURIComponent(taskId)}`;
const json = (method: string, body: unknown) => ({ method, body: JSON.stringify(body) });

const teamPath = (spaceId: string, teamId: string) =>
  `${space(spaceId)}/teams/${encodeURIComponent(teamId)}`;

/** Everything about a Space's teams and tasks that its server is asked for. */
export const createTasksAPI = (spaceRequest: SpaceRequest) => ({
  ...createProjectsAPI(spaceRequest),
  teamMembers: (spaceId: string, teamId: string) =>
    spaceRequest<{ members: TeamMember[] }>(`${teamPath(spaceId, teamId)}/members`),
  addTeamMember: (spaceId: string, teamId: string, userId: string, role: TeamRole = "member") =>
    spaceRequest<{ members: TeamMember[] }>(
      `${teamPath(spaceId, teamId)}/members`,
      json("POST", { user_id: userId, role }),
    ),
  setTeamMemberRole: (spaceId: string, teamId: string, userId: string, role: TeamRole) =>
    spaceRequest<{ members: TeamMember[] }>(
      `${teamPath(spaceId, teamId)}/members/${encodeURIComponent(userId)}`,
      json("PATCH", { role }),
    ),
  removeTeamMember: (spaceId: string, teamId: string, userId: string) =>
    spaceRequest<void>(`${teamPath(spaceId, teamId)}/members/${encodeURIComponent(userId)}`, {
      method: "DELETE",
    }),
  teams: (spaceId: string) => spaceRequest<{ teams: SpaceTeam[] }>(`${space(spaceId)}/teams`),
  createTeam: (
    spaceId: string,
    input: {
      name: string;
      key?: string;
      description?: string;
      repository_url?: string;
      repository_default_branch?: string;
      private?: boolean;
    },
  ) => spaceRequest<SpaceTeam>(`${space(spaceId)}/teams`, json("POST", input)),
  updateTeam: (
    spaceId: string,
    teamId: string,
    input: {
      name?: string;
      key?: string;
      description?: string;
      repository_url?: string;
      repository_default_branch?: string;
      private?: boolean;
      archived?: boolean;
      position?: number;
      revision?: number;
    },
  ) =>
    spaceRequest<SpaceTeam>(
      `${space(spaceId)}/teams/${encodeURIComponent(teamId)}`,
      json("PATCH", input),
    ),
  reorderTeams: (spaceId: string, teamIds: string[]) =>
    spaceRequest(`${space(spaceId)}/team-order`, json("PUT", { team_ids: teamIds })),
  deleteTeam: (spaceId: string, teamId: string) =>
    spaceRequest(`${space(spaceId)}/teams/${encodeURIComponent(teamId)}`, {
      method: "DELETE",
    }),
  openTasks: (spaceId: string) => spaceRequest<{ tasks: SpaceTask[] }>(`${space(spaceId)}/tasks`),
  closedTasks: (spaceId: string, within: TaskWithin = {}, before?: string) => {
    const query = new URLSearchParams({ scope: "closed", ...within });
    if (before) query.set("before", before);
    return spaceRequest<{ tasks: SpaceTask[]; next?: string }>(`${space(spaceId)}/tasks?${query}`);
  },
  archivedTasks: (spaceId: string, within: TaskWithin = {}) => {
    const query = new URLSearchParams({ scope: "archived", ...within });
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
  createTask: (spaceId: string, input: TaskChange & { team_id: string; title: string }) =>
    spaceRequest<SpaceTask>(`${space(spaceId)}/tasks`, json("POST", input)),
  updateTask: (spaceId: string, taskId: string, change: TaskChange) =>
    spaceRequest<SpaceTask>(
      `${space(spaceId)}/tasks/${encodeURIComponent(taskId)}`,
      json("PATCH", change),
    ),
  deleteTask: (spaceId: string, taskId: string) =>
    spaceRequest(`${space(spaceId)}/tasks/${encodeURIComponent(taskId)}`, { method: "DELETE" }),
  comment: (spaceId: string, taskId: string, body: string, parentId?: string) =>
    spaceRequest<TaskComment>(
      `${space(spaceId)}/tasks/${encodeURIComponent(taskId)}/comments`,
      json("POST", { body, ...(parentId ? { parent_id: parentId } : {}) }),
    ),
  editComment: (spaceId: string, commentId: string, body: string) =>
    spaceRequest<TaskComment>(
      `${space(spaceId)}/task-comments/${encodeURIComponent(commentId)}`,
      json("PATCH", { body }),
    ),
  resolveComment: (spaceId: string, commentId: string, resolved: boolean) =>
    spaceRequest<TaskComment>(
      `${space(spaceId)}/task-comments/${encodeURIComponent(commentId)}`,
      json("PATCH", { resolved }),
    ),
  react: (spaceId: string, commentId: string, emoji: string, on: boolean) =>
    spaceRequest<TaskComment>(
      `${space(spaceId)}/task-comments/${encodeURIComponent(commentId)}/reactions`,
      json("PUT", { emoji, on }),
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
  move: (spaceId: string, taskId: string, teamId: string, status?: string) =>
    spaceRequest<SpaceTask>(
      `${task(spaceId, taskId)}/move`,
      json("POST", { team_id: teamId, ...(status ? { status } : {}) }),
    ),
  duplicate: (spaceId: string, taskId: string, title?: string) =>
    spaceRequest<SpaceTask>(
      `${task(spaceId, taskId)}/duplicate`,
      json("POST", title ? { title } : {}),
    ),
  setups: (spaceId: string) =>
    spaceRequest<{ setups: TeamSetup[] }>(`${space(spaceId)}/team-setups`),
  updateSetup: (
    spaceId: string,
    teamId: string,
    input: {
      icon?: string;
      tone?: number;
      triage?: boolean;
      triage_priority?: boolean;
      estimates?: EstimateScale;
      cycle_weeks?: number;
      cycle_weekday?: number;
      cycle_started?: boolean;
      cycle_done?: boolean;
      time_zone?: string;
      include_subtasks?: boolean;
      columns?: { id: string; name: string; kind: string }[];
      fields?: Omit<TeamField, "position">[];
      templates?: Omit<TaskTemplate, "position">[];
    },
  ) =>
    spaceRequest<TeamSetup>(
      `${space(spaceId)}/teams/${encodeURIComponent(teamId)}/setup`,
      json("PATCH", input),
    ),
  feed: (spaceId: string, mine: boolean, mention?: string) => {
    const query = new URLSearchParams(mine ? { scope: "mine" } : {});
    if (mention) query.set("mention", mention);
    return spaceRequest<{ items: TaskFeedItem[] }>(`${space(spaceId)}/task-feed?${query}`);
  },
  labels: (spaceId: string) =>
    spaceRequest<{ labels: TaskLabel[] }>(`${space(spaceId)}/task-labels`),
  createLabel: (spaceId: string, name: string, tone: number) =>
    spaceRequest<TaskLabel>(`${space(spaceId)}/task-labels`, json("POST", { name, tone })),
});

export type TasksAPI = ReturnType<typeof createTasksAPI>;
