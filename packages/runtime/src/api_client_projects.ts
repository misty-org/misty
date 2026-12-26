import type { HttpTransportHelpers } from "./api_client_owner.js";

export const PROJECT_STATUSES = [
  "backlog",
  "planned",
  "in_progress",
  "completed",
  "canceled",
] as const;
export type SpaceProjectStatus = (typeof PROJECT_STATUSES)[number];

export const PROJECT_HEALTHS = ["on_track", "at_risk", "off_track"] as const;
export type SpaceProjectHealth = (typeof PROJECT_HEALTHS)[number];

/** A piece of work with an end that one or more teams share. */
export interface SpaceProject {
  id: string;
  space_id: string;
  name: string;
  summary?: string;
  status: SpaceProjectStatus;
  priority?: string;
  lead_user_id?: string;
  member_ids?: string[];
  team_ids: string[];
  start_on?: string;
  target_on?: string;
  milestones?: Array<{ id: string; name: string; description?: string; target_on?: string }>;
  /** What its newest update said. */
  health?: SpaceProjectHealth;
  health_at?: string;
  task_count?: number;
  done_count?: number;
  revision?: number;
  completed_at?: string;
  archived_at?: string;
}

export interface SpaceProjectUpdate {
  id: string;
  project_id: string;
  author_user_id?: string;
  health: SpaceProjectHealth;
  body: string;
  created_at?: string;
}

export interface SpaceProjectDetail {
  project: SpaceProject;
  description: string;
  updates: SpaceProjectUpdate[];
  resources: Array<{ id: string; url: string; title: string }>;
}

/** A null takes the lead or a date away. */
export interface SpaceProjectChange {
  name?: string;
  teamIds?: string[];
  summary?: string;
  description?: string;
  status?: string;
  priority?: string;
  leadUserId?: string | null;
  startOn?: string | null;
  targetOn?: string | null;
  archived?: boolean;
  revision?: number;
}

export interface ProjectsClient {
  list(): Promise<SpaceProject[]>;
  get(projectId: string): Promise<SpaceProjectDetail>;
  create(input: SpaceProjectChange & { name: string; teamIds: string[] }): Promise<SpaceProject>;
  update(projectId: string, input: SpaceProjectChange): Promise<SpaceProject>;
  addUpdate(
    projectId: string,
    input: { health: string; body: string },
  ): Promise<SpaceProjectUpdate>;
}

function projectBody(input: SpaceProjectChange) {
  const body = {
    name: input.name,
    team_ids: input.teamIds,
    summary: input.summary,
    description: input.description,
    status: input.status,
    priority: input.priority,
    lead_user_id: input.leadUserId === null ? "" : input.leadUserId,
    start_on: input.startOn === null ? "" : input.startOn,
    target_on: input.targetOn === null ? "" : input.targetOn,
    archived: input.archived,
    revision: input.revision,
  };
  return Object.fromEntries(Object.entries(body).filter(([, value]) => value !== undefined));
}

export function createProjectsClient(
  http: HttpTransportHelpers & { spacePath: string },
): ProjectsClient {
  const projectsPath = `${http.spacePath}/projects`;
  const projectPath = (projectId: string) => `${projectsPath}/${encodeURIComponent(projectId)}`;
  return {
    async list() {
      return http.unwrapArray<SpaceProject>(await http.requestJson(projectsPath), "projects");
    },
    get: (projectId) => http.requestJson<SpaceProjectDetail>(projectPath(projectId)),
    create: (input) => http.sendJson<SpaceProject>(projectsPath, "POST", projectBody(input)),
    update: (projectId, input) =>
      http.sendJson<SpaceProject>(projectPath(projectId), "PATCH", projectBody(input)),
    addUpdate: (projectId, input) =>
      http.sendJson<SpaceProjectUpdate>(`${projectPath(projectId)}/updates`, "POST", input),
  };
}
