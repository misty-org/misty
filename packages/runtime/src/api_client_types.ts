import type { ProjectsClient } from "./api_client_projects.js";
import type { TokenSource } from "./transport.js";

export type ServerApiOptions = {
  /** Server root or versioned API base, including any reverse proxy prefix. */
  server: string;
  spaceId: string;
  headers?: (request: { method: string; url: string }) => Promise<Record<string, string>> | Record<string, string>;
} & (
  | { token: TokenSource; fetch?: typeof globalThis.fetch }
  // The desktop app signs requests with its existing account session.
  | { token?: never; fetch: typeof globalThis.fetch }
);

export interface SpaceArtifact {
  id: string;
  space_id: string;
  name: string;
  mime: string;
  path?: string;
  size: number;
  current_version?: number;
  last_version?: number;
  version_count: number;
  created_by?: string;
  updated_by?: string;
  created_at?: string;
  updated_at?: string;
}

export interface SpaceArtifactPage {
  artifacts: SpaceArtifact[];
  next_cursor?: string;
}

export interface SpaceArtifactVersion {
  version: number;
  size?: number;
  sha256?: string;
  saved_by_user_id?: string;
  created_at?: string;
}

/** A group of people in a Space with their own tasks. */
export interface SpaceTeam {
  id: string;
  space_id: string;
  name: string;
  key?: string;
  description?: string;
  archived_at?: string | null;
  revision?: number;
  created_at?: string;
  updated_at?: string;
}

export interface SpaceTeamSetup {
  team_id: string;
  icon?: string;
  include_subtasks?: boolean;
  /** The team looks at what others ask of it before taking it on. */
  triage?: boolean;
  /** The scale it sizes tasks on, or nothing. */
  estimates?: string;
  cycle_weeks?: number;
  columns: Array<{ id: string; name: string; kind: string; position?: number }>;
  fields: Array<{
    id: string;
    name: string;
    kind: string;
    options?: string[];
    hidden_options?: string[];
    required?: boolean;
    default_value?: string;
    position?: number;
  }>;
  templates?: unknown[];
}

export interface SpaceTask {
  id: string;
  space_id: string;
  team_id: string;
  number?: number;
  key?: string;
  title: string;
  description?: string;
  status?: string;
  priority?: string;
  rank?: string;
  assignee_user_id?: string | null;
  column_id?: string | null;
  due_on?: string | null;
  start_on?: string | null;
  parent_task_id?: string | null;
  project_id?: string | null;
  milestone_id?: string | null;
  cycle_id?: string | null;
  estimate?: number | null;
  revision?: number;
  archived_at?: string | null;
  created_at?: string;
  updated_at?: string;
}

export interface SpaceTaskPage {
  tasks: SpaceTask[];
  next_cursor?: string;
}

export interface SpaceTaskSearchHit {
  task: {
    id: string;
    key: string;
    title: string;
    status?: string;
    priority?: string;
    assignee_user_id?: string;
  };
  excerpt?: string;
  where?: string;
}

export interface SpaceTaskLabel {
  id: string;
  space_id?: string;
  name: string;
  tone: number;
  position?: number;
}

export interface SpaceChannel {
  id: string;
  space_id: string;
  title: string;
  kind?: string;
  category_id?: string | null;
}

export interface MessageTextSpan {
  type: "text";
  text: string;
}

export interface SpaceMessage {
  id: string;
  space_id?: string;
  conversation_id?: string;
  seq?: number;
  author_id?: string;
  author_name?: string;
  content?: Array<{ type: string; text?: string; [key: string]: unknown }>;
  created_at?: string;
}

export interface SpaceMessagePage {
  messages: SpaceMessage[];
  has_older?: boolean;
  next_cursor?: string;
}

export interface SpaceMember {
  user_id: string;
  name: string;
  role?: string;
  roles?: string[];
}

export interface SpaceRole {
  id: string;
  name: string;
  color?: string;
  permissions?: string[];
}

export type MemoryOrigin = "you" | "agent" | "website" | "teammate";

export interface MemoryFileItem {
  id: string;
  server_id?: string;
  space_id: string | null;
  owner_user_id: string;
  owner_display_name?: string;
  path: string;
  content: string;
  byte_size?: number;
  is_public: boolean;
  version: number;
  last_writer_kind?: "user" | "bot";
  last_writer_id?: string;
  origin: MemoryOrigin;
  source_detail?: string;
  checked_version?: number;
  checked_at?: string | null;
  departed_at?: string | null;
  move_deadline_at?: string | null;
  trashed_at?: string | null;
  created_at?: string;
  updated_at?: string;
}

export interface MemoryFileSearchHit {
  id: string;
  space_id: string | null;
  owner_user_id: string;
  owner_display_name?: string;
  path: string;
  is_public: boolean;
  origin: MemoryOrigin;
  source_detail?: string;
  snippet: string;
  version: number;
  updated_at?: string;
}

export interface ArtifactsClient {
  list(options?: { cursor?: string; limit?: number }): Promise<SpaceArtifactPage>;
  get(artifactId: string): Promise<SpaceArtifact>;
  content(artifactId: string, version?: number): Promise<Uint8Array>;
  create(input: {
    name: string;
    mime?: string;
    path?: string;
    id?: string;
    bytes: Uint8Array;
  }): Promise<SpaceArtifact>;
  saveVersion(
    artifactId: string,
    bytes: Uint8Array,
    input?: { baseVersion?: number },
  ): Promise<SpaceArtifact>;
  rename(artifactId: string, name: string): Promise<SpaceArtifact>;
  listVersions(artifactId: string): Promise<SpaceArtifactVersion[]>;
  restoreVersion(artifactId: string, version: number): Promise<SpaceArtifact>;
  usage(): Promise<Record<string, unknown>>;
}

export interface TeamsClient {
  list(): Promise<SpaceTeam[]>;
  get(teamId: string): Promise<SpaceTeam>;
  create(input: { name: string; key?: string; description?: string }): Promise<SpaceTeam>;
  update(
    teamId: string,
    input: { name?: string; key?: string; description?: string; archived?: boolean; revision?: number },
  ): Promise<SpaceTeam>;
  listMembers(teamId: string): Promise<unknown[]>;
  addMember(teamId: string, userId: string, role?: string): Promise<unknown>;
  updateMember(teamId: string, userId: string, role: string): Promise<unknown>;
  removeMember(teamId: string, userId: string): Promise<void>;
  getSetup(teamId: string): Promise<SpaceTeamSetup>;
  updateSetup(
    teamId: string,
    setup: { columns?: unknown[]; fields?: unknown[]; icon?: string; include_subtasks?: boolean },
  ): Promise<SpaceTeamSetup>;
  listTasks(options?: {
    teamId?: string;
    projectId?: string;
    cycleId?: string;
    scope?: "open" | "closed" | "archived";
    status?: string;
    assigneeUserId?: string;
    before?: string;
    cursor?: string;
    limit?: number;
  }): Promise<SpaceTaskPage>;
  searchTasks(query: string, options?: { teamId?: string; limit?: number }): Promise<SpaceTaskSearchHit[]>;
  getTask(taskId: string): Promise<Record<string, unknown>>;
  createTask(input: {
    teamId: string;
    title: string;
    description?: string;
    status?: string;
    priority?: string;
    assigneeUserId?: string;
    dueOn?: string;
    columnId?: string;
    parentTaskId?: string;
    projectId?: string;
    milestoneId?: string;
    cycleId?: string;
    estimate?: number;
    requestId?: string;
  }): Promise<SpaceTask>;
  updateTask(
    taskId: string,
    input: {
      title?: string;
      description?: string;
      status?: string;
      priority?: string;
      assigneeUserId?: string | null;
      dueOn?: string | null;
      columnId?: string | null;
      projectId?: string | null;
      milestoneId?: string | null;
      cycleId?: string | null;
      estimate?: number | null;
      archived?: boolean;
      revision?: number;
    },
  ): Promise<SpaceTask>;
  moveTask(
    taskId: string,
    input: { teamId?: string; status?: string; columnId?: string; rank?: string },
  ): Promise<SpaceTask>;
  duplicateTask(taskId: string, title?: string): Promise<SpaceTask>;
  taskFeed(): Promise<unknown[]>;
  addComment(taskId: string, body: string, requestId?: string): Promise<unknown>;
  updateComment(commentId: string, body: string): Promise<unknown>;
  deleteComment(commentId: string): Promise<void>;
  listLabels(): Promise<SpaceTaskLabel[]>;
  createLabel(input: { name: string; tone?: number }): Promise<SpaceTaskLabel>;
  updateLabel(labelId: string, input: { name?: string; tone?: number }): Promise<SpaceTaskLabel>;
  deleteLabel(labelId: string): Promise<void>;
  addLink(taskId: string, input: { url: string; title?: string }): Promise<unknown>;
  deleteLink(taskId: string, linkId: string): Promise<void>;
  addRelation(taskId: string, input: { relatedTaskId: string; kind: string }): Promise<unknown>;
  deleteRelation(taskId: string, relationId: string): Promise<void>;
}

export interface SpacesClient {
  listSpaces(): Promise<Record<string, unknown>[]>;
  info(): Promise<Record<string, unknown>>;
  createSpace(input: { name: string }): Promise<Record<string, unknown>>;
  updateSpace(input: { name: string }): Promise<Record<string, unknown>>;
  searchAll(query: string): Promise<Record<string, unknown>>;
  channels(): Promise<SpaceChannel[]>;
  createChannel(input: { title: string; kind?: string; categoryId?: string }): Promise<SpaceChannel>;
  updateChannel(conversationId: string, input: { title: string }): Promise<SpaceChannel>;
  createCategory(name: string): Promise<unknown>;
  updateCategory(categoryId: string, name: string): Promise<unknown>;
  deleteCategory(categoryId: string): Promise<void>;
  members(): Promise<SpaceMember[]>;
  readMessages(
    channelId: string,
    options?: { before?: string | number; limit?: number },
  ): Promise<SpaceMessagePage>;
  readThread(
    threadRootId: string,
    options?: { channelId?: string; before?: string | number; limit?: number },
  ): Promise<SpaceMessagePage>;
  searchMessages(
    query: string,
    options?: { channelId?: string; cursor?: string; limit?: number },
  ): Promise<SpaceMessagePage>;
  sendMessage(
    channelId: string,
    text: string,
    options?: { replyToMessageId?: string; threadRootId?: string },
  ): Promise<SpaceMessage>;
  editMessage(channelId: string, messageId: string, text: string): Promise<SpaceMessage>;
  reactMessage(channelId: string, messageId: string, emoji: string): Promise<unknown>;
  unreactMessage(channelId: string, messageId: string, emoji: string): Promise<void>;
  pinMessage(channelId: string, messageId: string): Promise<unknown>;
  unpinMessage(channelId: string, messageId: string): Promise<void>;
  markRead(channelId: string, seq?: number): Promise<unknown>;
  listThreads(): Promise<unknown[]>;
  listInvitations(): Promise<unknown[]>;
  createInvitation(input: { email?: string; username?: string }): Promise<unknown>;
  revokeInvitation(inviteId: string): Promise<void>;
  listJoinRequests(): Promise<unknown[]>;
  decideJoinRequest(userId: string, approve: boolean): Promise<unknown>;
  listRoles(): Promise<SpaceRole[]>;
  createRole(input: { name: string; color?: string; permissions?: string[] }): Promise<SpaceRole>;
  updateRole(roleId: string, input: { name?: string; color?: string; permissions?: string[] }): Promise<SpaceRole>;
  deleteRole(roleId: string): Promise<void>;
  setMemberRoles(userId: string, roleIds: string[]): Promise<unknown>;
  removeMember(userId: string): Promise<void>;
}

export interface MemoryClient {
  list(options?: {
    spaceId?: string;
    prefix?: string;
    includeTeammates?: boolean;
    includeTrash?: boolean;
  }): Promise<MemoryFileItem[]>;
  get(fileId: string): Promise<MemoryFileItem>;
  readByPath(input: { spaceId: string; path: string; ownerUserId?: string }): Promise<MemoryFileItem>;
  search(input: {
    query: string;
    spaceId?: string;
    includeTeammates?: boolean;
    limit?: number;
  }): Promise<MemoryFileSearchHit[]>;
  write(input: {
    spaceId: string;
    path: string;
    content: string;
    expectedVersion?: number;
    origin?: MemoryOrigin;
    sourceDetail?: string;
  }): Promise<MemoryFileItem>;
  move(
    fileId: string,
    input: { targetSpaceId?: string; targetPath: string; expectedVersion: number },
  ): Promise<MemoryFileItem>;
  trash(fileId: string, expectedVersion: number): Promise<MemoryFileItem>;
  restore(fileId: string): Promise<MemoryFileItem>;
  requestPublic(
    fileId: string,
    input: { expectedVersion: number; reason?: string },
  ): Promise<Record<string, unknown>>;
}

export interface CalendarClient {
  read(input: { from: string; to: string; includeSuggestions?: boolean }): Promise<Record<string, unknown>>;
  availability(input: { from: string; to: string; minMinutes?: number }): Promise<Record<string, unknown>>;
  change(input: { note?: string; items: unknown[]; requestId?: string }): Promise<Record<string, unknown>>;
  undo(changeId: string): Promise<Record<string, unknown>>;
}

export interface PagesClient {
  list(options?: { botId?: string; jobId?: string; limit?: number }): Promise<Record<string, unknown>[]>;
  get(pageId: string): Promise<Record<string, unknown>>;
  create(input: {
    title: string;
    body: string;
    sources?: unknown[];
    notChecked?: string[];
    calendarEventId?: string;
    origin?: MemoryOrigin;
    sourceDetail?: string;
  }): Promise<Record<string, unknown>>;
  update(
    pageId: string,
    input: {
      title?: string;
      body?: string;
      sources?: unknown[];
      notChecked?: string[];
      revision: number;
    },
  ): Promise<Record<string, unknown>>;
  trash(pageId: string): Promise<Record<string, unknown>>;
  addToLibrary(
    pageId: string,
    input: { spaceId: string; name?: string },
  ): Promise<Record<string, unknown>>;
}

export interface AutomationsClient {
  list(options?: { botId?: string }): Promise<Record<string, unknown>[]>;
  get(automationId: string): Promise<Record<string, unknown>>;
  save(input: {
    automationId?: string;
    botId: string;
    deviceId: string;
    name: string;
    cronExpr: string;
    timezone?: string;
    prompt?: string;
    scriptText?: string;
    scriptTools?: string[];
    timeLimitSeconds?: number;
  }): Promise<Record<string, unknown>>;
  setEnabled(automationId: string, enabled: boolean): Promise<Record<string, unknown>>;
  trash(automationId: string): Promise<Record<string, unknown>>;
  runNow(automationId: string): Promise<Record<string, unknown>>;
  history(automationId: string, limit?: number): Promise<Record<string, unknown>[]>;
}

export interface BotsClient {
  list(): Promise<Record<string, unknown>[]>;
  get(botId: string): Promise<Record<string, unknown>>;
  ask(input: { toBotId: string; question: string }): Promise<Record<string, unknown>>;
  delegate(input: {
    toBotId: string;
    prompt: string;
    spaceIds?: string[];
  }): Promise<Record<string, unknown>>;
  jobHistory(input: {
    botId: string;
    jobId?: string;
    turnId?: string;
  }): Promise<Record<string, unknown>>;
}

export interface DirectSpaceClients {
  artifacts: ArtifactsClient;
  teams: TeamsClient;
  projects: ProjectsClient;
  spaces: SpacesClient;
  memory: MemoryClient;
  calendar: CalendarClient;
  pages: PagesClient;
  automations: AutomationsClient;
  bots: BotsClient;
  forSpace?(spaceId: string): DirectSpaceClients;
}
