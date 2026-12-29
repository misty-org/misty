import { MistyError } from "./errors.js";
import { createOwnerClients } from "./api_client_owner.js";
import { createProjectsClient } from "./api_client_projects.js";
import type {
  ArtifactsClient,
  DirectSpaceClients,
  MessageTextSpan,
  ServerApiOptions,
  SpaceArtifact,
  SpaceArtifactVersion,
  SpaceChannel,
  SpaceMember,
  SpaceMessage,
  SpaceRole,
  SpacesClient,
  SpaceTask,
  SpaceTaskLabel,
  SpaceTaskSearchHit,
  SpaceTeam,
  SpaceTeamSetup,
  TeamsClient,
} from "./api_client_types.js";

export type * from "./api_client_projects.js";
export type * from "./api_client_types.js";

const GENERAL_CHANNEL_ID = "general";

interface PresignedUploadTarget {
  url: string;
  method?: string;
  headers?: Record<string, string>;
}

interface ArtifactUploadReservation {
  upload_id: string;
  present?: boolean;
  single?: PresignedUploadTarget;
  multipart?: {
    part_size: number;
    parts: Array<{ number: number; url: string }>;
  };
}

function baseUrl(server: string): string {
  // All direct routes already start with /v1, including the URL signed by the device.
  return server.replace(/\/+$/, "").replace(/\/v1$/i, "");
}

function toArrayBuffer(bytes: Uint8Array): ArrayBuffer {
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  return copy.buffer;
}

async function sha256Hex(bytes: Uint8Array): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", toArrayBuffer(bytes));
  return Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, "0")).join("");
}

function isGeneralChannel(channelId?: string | null): boolean {
  const trimmed = (channelId ?? "").trim();
  return trimmed === "" || trimmed === GENERAL_CHANNEL_ID;
}

function textContentSpans(text: string): MessageTextSpan[] {
  return [{ type: "text", text }];
}

function queryString(params: Record<string, string | number | boolean | undefined>): string {
  const search = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value === undefined || value === "") continue;
    search.set(key, String(value));
  }
  const encoded = search.toString();
  return encoded ? `?${encoded}` : "";
}

function optionalStringField(res: unknown, ...keys: string[]): string | undefined {
  if (!res || typeof res !== "object") return undefined;
  const rec = res as Record<string, unknown>;
  for (const key of keys) {
    const val = rec[key];
    if (typeof val === "string" && val.length > 0) return val;
  }
  return undefined;
}

function unwrapArray<T>(res: unknown, ...keys: string[]): T[] {
  if (Array.isArray(res)) return res as T[];
  if (res && typeof res === "object") {
    const rec = res as Record<string, unknown>;
    for (const k of keys) {
      if (Array.isArray(rec[k])) return rec[k] as T[];
    }
  }
  const expected = keys.length > 0 ? keys.join(" | ") : "array";
  throw new MistyError(
    "internal",
    `Unexpected server response shape: expected array under [${expected}].`,
  );
}

export function createDirectSpaceClients(options: ServerApiOptions): DirectSpaceClients {
  const fetchImpl = options.fetch ?? globalThis.fetch;
  const origin = baseUrl(options.server);
  const spacePath = `/v1/spaces/${encodeURIComponent(options.spaceId)}`;

  const authHeaders = async (
    path: string,
    method: string,
    extra?: Record<string, string>,
  ): Promise<Headers> => {
    const headers = new Headers(extra);
    if (options.token) headers.set("Authorization", `Bearer ${await options.token()}`);
    if (options.headers) {
      const custom = await options.headers({ method, url: origin + path });
      for (const [k, v] of Object.entries(custom)) headers.set(k, v);
    }
    return headers;
  };

  const mapHttpErrorCode = (status: number) => {
    if (status === 404) return "not_found" as const;
    if (status === 403 || status === 401) return "permission_denied" as const;
    if (status === 409) return "conflict" as const;
    if (status === 400 || status === 422) return "invalid" as const;
    return "internal" as const;
  };

  const requestJson = async <T>(path: string, init: RequestInit = {}): Promise<T> => {
    const headers = await authHeaders(
      path,
      init.method ?? "GET",
      init.headers as Record<string, string> | undefined,
    );
    const response = await fetchImpl(`${origin}${path}`, { ...init, headers });
    if (!response.ok) {
      const text = await response.text().catch(() => "");
      throw new MistyError(
        mapHttpErrorCode(response.status),
        text || `Server responded ${response.status} for ${path}`,
      );
    }
    if (response.status === 204) return undefined as T;
    const contentType = response.headers.get("content-type") ?? "";
    if (!contentType.includes("json")) {
      const txt = await response.text().catch(() => "");
      if (!txt.trim()) return undefined as T;
      try {
        return JSON.parse(txt) as T;
      } catch {
        throw new MistyError("internal", `Server returned non-JSON response for ${path}`);
      }
    }
    return (await response.json()) as T;
  };

  const sendJson = <T>(
    path: string,
    method: string,
    body?: unknown,
    extraHeaders?: Record<string, string>,
  ): Promise<T> =>
    requestJson<T>(path, {
      method,
      headers: { "Content-Type": "application/json", ...extraHeaders },
      ...(body === undefined ? {} : { body: JSON.stringify(body) }),
    });

  const requestBytes = async (path: string): Promise<Uint8Array> => {
    const headers = await authHeaders(path, "GET");
    const response = await fetchImpl(`${origin}${path}`, { headers });
    if (!response.ok) {
      throw new MistyError(
        mapHttpErrorCode(response.status),
        `Server responded ${response.status} for ${path}`,
      );
    }
    return new Uint8Array(await response.arrayBuffer());
  };

  const putPresignedPart = async (target: PresignedUploadTarget, chunk: Uint8Array): Promise<string> => {
    const headers = new Headers();
    for (const [name, value] of Object.entries(target.headers ?? {})) {
      if (!["content-length", "host", "connection"].includes(name.toLowerCase())) {
        headers.set(name, value);
      }
    }
    const response = await fetchImpl(target.url, {
      method: target.method ?? "PUT",
      headers,
      body: toArrayBuffer(chunk),
    });
    if (!response.ok) {
      throw new MistyError("save_failed", `Artifact upload transfer failed with status ${response.status}.`);
    }
    return response.headers.get("ETag") ?? "";
  };

  const uploadArtifactBytes = async (bytes: Uint8Array): Promise<string> => {
    const sha256 = await sha256Hex(bytes);
    const reservation = await sendJson<ArtifactUploadReservation>(`${spacePath}/artifacts/uploads`, "POST", {
      sha256,
      size: bytes.byteLength,
    });
    if (!reservation?.upload_id) {
      throw new MistyError("internal", "Artifact upload reservation did not return upload_id.");
    }
    if (reservation.present) return reservation.upload_id;

    const parts: Array<{ number: number; etag: string }> = [];
    if (reservation.single) {
      await putPresignedPart(reservation.single, bytes);
    } else if (reservation.multipart) {
      const partSize = reservation.multipart.part_size;
      for (const part of reservation.multipart.parts) {
        const start = (part.number - 1) * partSize;
        if (start >= bytes.byteLength) continue;
        const etag = await putPresignedPart(
          { url: part.url, method: "PUT" },
          bytes.subarray(start, Math.min(bytes.byteLength, start + partSize)),
        );
        parts.push({ number: part.number, etag });
      }
    } else {
      throw new MistyError("internal", "Artifact upload reservation returned no transfer target.");
    }

    await sendJson(
      `${spacePath}/artifacts/uploads/${encodeURIComponent(reservation.upload_id)}/complete`,
      "POST",
      parts.length > 0 ? { parts } : {},
    );
    return reservation.upload_id;
  };

  const artifacts: ArtifactsClient = {
    async list(filter) {
      const qs = queryString({
        cursor: filter?.cursor,
        limit: filter?.limit,
      });
      const res = await requestJson<unknown>(`${spacePath}/artifacts${qs}`);
      const list = unwrapArray<SpaceArtifact>(res, "artifacts");
      const nextCursor = optionalStringField(res, "next_cursor");
      return { artifacts: list, ...(nextCursor ? { next_cursor: nextCursor } : {}) };
    },
    get: (artifactId) =>
      requestJson<SpaceArtifact>(`${spacePath}/artifacts/${encodeURIComponent(artifactId)}`),
    content: (artifactId, version) => {
      const qs = queryString({ version });
      return requestBytes(`${spacePath}/artifacts/${encodeURIComponent(artifactId)}/content${qs}`);
    },
    async create(input) {
      const uploadId = await uploadArtifactBytes(input.bytes);
      const id = input.id?.trim() || `art_${crypto.randomUUID()}`;
      return sendJson<SpaceArtifact>(`${spacePath}/artifacts`, "POST", {
        id,
        name: input.name,
        mime: input.mime ?? "application/octet-stream",
        path: input.path ?? "",
        upload_id: uploadId,
        ...(input.notebookId ? { notebook_id: input.notebookId } : {}),
      });
    },
    async saveVersion(artifactId, bytes, input) {
      const baseVersion = input?.baseVersion;
      let nextVersion: number;
      if (baseVersion !== undefined) {
        nextVersion = baseVersion + 1;
      } else {
        const current = await artifacts.get(artifactId);
        nextVersion =
          Math.max(
            current.last_version ?? 0,
            current.current_version ?? 0,
            current.version_count ?? 0,
            1,
          ) + 1;
      }
      const uploadId = await uploadArtifactBytes(bytes);
      return sendJson<SpaceArtifact>(
        `${spacePath}/artifacts/${encodeURIComponent(artifactId)}/versions`,
        "POST",
        {
          upload_id: uploadId,
          version: nextVersion,
        },
      );
    },
    rename: (artifactId, name) =>
      sendJson<SpaceArtifact>(`${spacePath}/artifacts/${encodeURIComponent(artifactId)}`, "PATCH", {
        name,
      }),
    async listVersions(artifactId) {
      return unwrapArray<SpaceArtifactVersion>(
        await requestJson(`${spacePath}/artifacts/${encodeURIComponent(artifactId)}/versions`),
        "versions",
      );
    },
    restoreVersion: (artifactId, version) =>
      sendJson<SpaceArtifact>(
        `${spacePath}/artifacts/${encodeURIComponent(artifactId)}/versions/${version}/restore`,
        "POST",
        {},
      ),
    usage: () => requestJson<Record<string, unknown>>(`${spacePath}/library/usage`),
  };

  const teams: TeamsClient = {
    async list() {
      return unwrapArray<SpaceTeam>(await requestJson(`${spacePath}/teams`), "teams");
    },
    async get(teamId) {
      const team = (await teams.list()).find((item) => item.id === teamId);
      if (!team) throw new MistyError("not_found", "Team not found.");
      return team;
    },
    create: (input) =>
      sendJson<SpaceTeam>(`${spacePath}/teams`, "POST", {
        name: input.name,
        ...(input.key === undefined ? {} : { key: input.key }),
        ...(input.description === undefined ? {} : { description: input.description }),
      }),
    update: (teamId, input) =>
      sendJson<SpaceTeam>(`${spacePath}/teams/${encodeURIComponent(teamId)}`, "PATCH", {
        ...(input.name === undefined ? {} : { name: input.name }),
        ...(input.key === undefined ? {} : { key: input.key }),
        ...(input.description === undefined ? {} : { description: input.description }),
        ...(input.archived === undefined ? {} : { archived: input.archived }),
        ...(input.revision === undefined ? {} : { revision: input.revision }),
      }),
    async listMembers(teamId) {
      return unwrapArray(
        await requestJson(`${spacePath}/teams/${encodeURIComponent(teamId)}/members`),
        "members",
      );
    },
    addMember: (teamId, userId, role) =>
      sendJson(`${spacePath}/teams/${encodeURIComponent(teamId)}/members`, "POST", {
        user_id: userId,
        ...(role ? { role } : {}),
      }),
    updateMember: (teamId, userId, role) =>
      sendJson(
        `${spacePath}/teams/${encodeURIComponent(teamId)}/members/${encodeURIComponent(userId)}`,
        "PATCH",
        { role },
      ),
    removeMember: (teamId, userId) =>
      requestJson<void>(
        `${spacePath}/teams/${encodeURIComponent(teamId)}/members/${encodeURIComponent(userId)}`,
        { method: "DELETE" },
      ),
    async getSetup(teamId) {
      const setups = unwrapArray<SpaceTeamSetup>(
        await requestJson(`${spacePath}/team-setups`),
        "setups",
      );
      const found = setups.find((setup) => setup.team_id === teamId);
      if (!found) throw new MistyError("not_found", `Team setup for "${teamId}" not found.`);
      return found;
    },
    updateSetup: (teamId, setup) =>
      sendJson<SpaceTeamSetup>(
        `${spacePath}/teams/${encodeURIComponent(teamId)}/setup`,
        "PATCH",
        setup,
      ),
    async listTasks(filter) {
      const qs = queryString({
        team: filter?.teamId,
        project: filter?.projectId,
        cycle: filter?.cycleId,
        scope: filter?.scope && filter.scope !== "open" ? filter.scope : undefined,
        before: filter?.before ?? filter?.cursor,
        limit: filter?.limit,
      });
      const res = await requestJson<unknown>(`${spacePath}/tasks${qs}`);
      let tasks = unwrapArray<SpaceTask>(res, "tasks");
      if (filter?.status) {
        tasks = tasks.filter((task) => task.status === filter.status);
      }
      if (filter?.assigneeUserId) {
        tasks = tasks.filter((task) => task.assignee_user_id === filter.assigneeUserId);
      }
      const nextCursor = optionalStringField(res, "next", "next_cursor");
      return { tasks, ...(nextCursor ? { next_cursor: nextCursor } : {}) };
    },
    async searchTasks(query, filter) {
      const qs = queryString({ q: query, team: filter?.teamId });
      let hits = unwrapArray<SpaceTaskSearchHit>(
        await requestJson(`${spacePath}/tasks/search${qs}`),
        "hits",
      );
      if (filter?.teamId) {
        // A hit names its team only by the letters of its key.
        const { key } = await teams.get(filter.teamId);
        hits = hits.filter((hit) => hit.task.key.slice(0, hit.task.key.lastIndexOf("-")) === key);
      }
      if (filter?.limit !== undefined && filter.limit > 0) {
        hits = hits.slice(0, filter.limit);
      }
      return hits;
    },
    getTask: (taskId) =>
      requestJson<Record<string, unknown>>(`${spacePath}/tasks/${encodeURIComponent(taskId)}`),
    createTask(input) {
      const teamId = input.teamId?.trim();
      if (!teamId) {
        return Promise.reject(new MistyError("invalid", "Creating a task requires teamId."));
      }
      return sendJson<SpaceTask>(
        `${spacePath}/tasks`,
        "POST",
        {
          team_id: teamId,
          title: input.title,
          ...(input.description === undefined ? {} : { description: input.description }),
          ...(input.status === undefined ? {} : { status: input.status }),
          ...(input.priority === undefined ? {} : { priority: input.priority }),
          ...(input.assigneeUserId === undefined ? {} : { assignee_user_id: input.assigneeUserId }),
          ...(input.dueOn === undefined ? {} : { due_on: input.dueOn }),
          ...(input.columnId === undefined ? {} : { column_id: input.columnId }),
          ...(input.parentTaskId === undefined ? {} : { parent_task_id: input.parentTaskId }),
          ...(input.projectId === undefined ? {} : { project_id: input.projectId }),
          ...(input.milestoneId === undefined ? {} : { milestone_id: input.milestoneId }),
          ...(input.cycleId === undefined ? {} : { cycle_id: input.cycleId }),
          ...(input.estimate === undefined ? {} : { estimate: input.estimate }),
        },
        input.requestId ? { "Idempotency-Key": input.requestId } : undefined,
      );
    },
    updateTask: (taskId, input) =>
      sendJson<SpaceTask>(`${spacePath}/tasks/${encodeURIComponent(taskId)}`, "PATCH", {
        ...(input.title === undefined ? {} : { title: input.title }),
        ...(input.description === undefined ? {} : { description: input.description }),
        ...(input.status === undefined ? {} : { status: input.status }),
        ...(input.priority === undefined ? {} : { priority: input.priority }),
        // The server clears these with a blank and skips a null.
        ...(input.assigneeUserId === undefined ? {} : { assignee_user_id: input.assigneeUserId ?? "" }),
        ...(input.dueOn === undefined ? {} : { due_on: input.dueOn ?? "" }),
        ...(input.columnId === undefined ? {} : { column_id: input.columnId ?? "" }),
        ...(input.projectId === undefined ? {} : { project_id: input.projectId ?? "" }),
        ...(input.milestoneId === undefined ? {} : { milestone_id: input.milestoneId ?? "" }),
        ...(input.cycleId === undefined ? {} : { cycle_id: input.cycleId ?? "" }),
        ...(input.estimate === undefined ? {} : { estimate: input.estimate }),
        ...(input.archived === undefined ? {} : { archived: input.archived }),
        ...(input.revision === undefined ? {} : { revision: input.revision }),
      }),
    moveTask: (taskId, input) => {
      if (input.teamId) {
        return sendJson<SpaceTask>(`${spacePath}/tasks/${encodeURIComponent(taskId)}/move`, "POST", {
          team_id: input.teamId,
          ...(input.status === undefined ? {} : { status: input.status }),
        });
      }
      return sendJson<SpaceTask>(`${spacePath}/tasks/${encodeURIComponent(taskId)}`, "PATCH", {
        ...(input.columnId === undefined ? {} : { column_id: input.columnId }),
        ...(input.rank === undefined ? {} : { after: input.rank }),
        ...(input.status === undefined ? {} : { status: input.status }),
      });
    },
    duplicateTask: (taskId, title) =>
      sendJson<SpaceTask>(
        `${spacePath}/tasks/${encodeURIComponent(taskId)}/duplicate`,
        "POST",
        title ? { title } : {},
      ),
    async taskFeed() {
      return unwrapArray(await requestJson(`${spacePath}/task-feed`), "items");
    },
    addComment: (taskId, body, requestId) =>
      sendJson(
        `${spacePath}/tasks/${encodeURIComponent(taskId)}/comments`,
        "POST",
        { body },
        requestId ? { "Idempotency-Key": requestId } : undefined,
      ),
    updateComment: (commentId, body) =>
      sendJson(`${spacePath}/task-comments/${encodeURIComponent(commentId)}`, "PATCH", { body }),
    deleteComment: (commentId) =>
      requestJson<void>(`${spacePath}/task-comments/${encodeURIComponent(commentId)}`, {
        method: "DELETE",
      }),
    async listLabels() {
      return unwrapArray<SpaceTaskLabel>(await requestJson(`${spacePath}/task-labels`), "labels");
    },
    createLabel: (input) =>
      sendJson<SpaceTaskLabel>(`${spacePath}/task-labels`, "POST", {
        name: input.name,
        ...(input.tone === undefined ? {} : { tone: input.tone }),
      }),
    updateLabel: (labelId, input) =>
      sendJson<SpaceTaskLabel>(
        `${spacePath}/task-labels/${encodeURIComponent(labelId)}`,
        "PATCH",
        {
          ...(input.name === undefined ? {} : { name: input.name }),
          ...(input.tone === undefined ? {} : { tone: input.tone }),
        },
      ),
    deleteLabel: (labelId) =>
      requestJson<void>(`${spacePath}/task-labels/${encodeURIComponent(labelId)}`, {
        method: "DELETE",
      }),
    addLink: (taskId, input) =>
      sendJson(`${spacePath}/tasks/${encodeURIComponent(taskId)}/links`, "POST", {
        url: input.url,
        ...(input.title === undefined ? {} : { title: input.title }),
      }),
    deleteLink: (taskId, linkId) =>
      requestJson<void>(
        `${spacePath}/tasks/${encodeURIComponent(taskId)}/links/${encodeURIComponent(linkId)}`,
        { method: "DELETE" },
      ),
    addRelation: (taskId, input) =>
      sendJson(`${spacePath}/tasks/${encodeURIComponent(taskId)}/relations`, "POST", {
        task_id: input.relatedTaskId,
        kind: input.kind,
      }),
    deleteRelation: (taskId, relationId) =>
      requestJson<void>(
        `${spacePath}/tasks/${encodeURIComponent(taskId)}/relations/${encodeURIComponent(relationId)}`,
        { method: "DELETE" },
      ),
  };

  const messageBasePath = (channelId: string) =>
    isGeneralChannel(channelId)
      ? `${spacePath}/messages`
      : `${spacePath}/conversations/${encodeURIComponent(channelId)}/messages`;

  const spaces: SpacesClient = {
    async listSpaces() {
      return unwrapArray<Record<string, unknown>>(await requestJson("/v1/spaces"), "spaces");
    },
    info: () => requestJson<Record<string, unknown>>(spacePath),
    createSpace: (input) => sendJson<Record<string, unknown>>("/v1/spaces", "POST", { name: input.name }),
    updateSpace: (input) => sendJson<Record<string, unknown>>(spacePath, "PATCH", { name: input.name }),
    searchAll: (query) =>
      requestJson<Record<string, unknown>>(
        `/v1/search${queryString({ q: query, space_id: options.spaceId })}`,
      ),
    async channels() {
      const channels = unwrapArray<SpaceChannel>(
        await requestJson(`${spacePath}/conversations`),
        "conversations",
        "channels",
      );
      if (channels.some((channel) => channel.id === GENERAL_CHANNEL_ID)) {
        return channels;
      }
      return [
        { id: GENERAL_CHANNEL_ID, space_id: options.spaceId, title: "General", kind: "general" },
        ...channels,
      ];
    },
    createChannel: (input) =>
      sendJson<SpaceChannel>(`${spacePath}/conversations`, "POST", {
        title: input.title,
        ...(input.kind ? { kind: input.kind } : {}),
        ...(input.categoryId ? { category_id: input.categoryId } : {}),
      }),
    updateChannel: (conversationId, input) =>
      sendJson<SpaceChannel>(
        `${spacePath}/conversations/${encodeURIComponent(conversationId)}`,
        "PATCH",
        { title: input.title },
      ),
    createCategory: (name) => sendJson(`${spacePath}/categories`, "POST", { name }),
    updateCategory: (categoryId, name) =>
      sendJson(`${spacePath}/categories/${encodeURIComponent(categoryId)}`, "PATCH", { name }),
    deleteCategory: (categoryId) =>
      requestJson<void>(`${spacePath}/categories/${encodeURIComponent(categoryId)}`, {
        method: "DELETE",
      }),
    async members() {
      return unwrapArray<SpaceMember>(await requestJson(`${spacePath}/members`), "members");
    },
    async readMessages(channelId, opts) {
      const qs = queryString({
        before: opts?.before,
        limit: opts?.limit ?? 50,
      });
      const res = await requestJson<unknown>(`${messageBasePath(channelId)}${qs}`);
      const messages = unwrapArray<SpaceMessage>(res, "messages");
      const nextCursor = optionalStringField(res, "next_cursor", "next");
      return { messages, ...(nextCursor ? { next_cursor: nextCursor } : {}) };
    },
    async readThread(threadRootId, opts) {
      const qs = queryString({
        before: opts?.before,
        limit: opts?.limit,
      });
      const res = await requestJson<unknown>(
        `${spacePath}/messages/${encodeURIComponent(threadRootId)}/replies${qs}`,
      );
      const messages = unwrapArray<SpaceMessage>(res, "messages");
      const hasOlder =
        typeof res === "object" && res !== null && (res as Record<string, unknown>).has_older === true;
      const nextCursor = optionalStringField(res, "next_cursor", "next");
      return {
        messages,
        ...(hasOlder ? { has_older: true } : {}),
        ...(nextCursor ? { next_cursor: nextCursor } : {}),
      };
    },
    async searchMessages(query, opts) {
      const qs = queryString({
        q: query,
        channel_id: opts?.channelId && !isGeneralChannel(opts.channelId) ? opts.channelId : undefined,
        cursor: opts?.cursor,
        limit: opts?.limit,
      });
      const res = await requestJson<unknown>(`${spacePath}/messages/search${qs}`);
      const messages = unwrapArray<SpaceMessage>(res, "messages");
      const nextCursor = optionalStringField(res, "next_cursor", "next");
      return { messages, ...(nextCursor ? { next_cursor: nextCursor } : {}) };
    },
    sendMessage: (channelId, text, opts) =>
      sendJson<SpaceMessage>(messageBasePath(channelId), "POST", {
        content: textContentSpans(text),
        ...(opts?.replyToMessageId ? { reply_to_message_id: opts.replyToMessageId } : {}),
        ...(opts?.threadRootId ? { thread_root_id: opts.threadRootId } : {}),
      }),
    editMessage: (channelId, messageId, text) =>
      sendJson<SpaceMessage>(
        `${messageBasePath(channelId)}/${encodeURIComponent(messageId)}`,
        "PUT",
        { content: textContentSpans(text) },
      ),
    reactMessage: (channelId, messageId, emoji) =>
      requestJson(
        `${messageBasePath(channelId)}/${encodeURIComponent(messageId)}/reactions/${encodeURIComponent(emoji)}`,
        { method: "PUT" },
      ),
    unreactMessage: (channelId, messageId, emoji) =>
      requestJson<void>(
        `${messageBasePath(channelId)}/${encodeURIComponent(messageId)}/reactions/${encodeURIComponent(emoji)}`,
        { method: "DELETE" },
      ),
    pinMessage: (channelId, messageId) =>
      requestJson(`${messageBasePath(channelId)}/${encodeURIComponent(messageId)}/pin`, {
        method: "PUT",
      }),
    unpinMessage: (channelId, messageId) =>
      requestJson<void>(`${messageBasePath(channelId)}/${encodeURIComponent(messageId)}/pin`, {
        method: "DELETE",
      }),
    markRead: (channelId, seq) => {
      const path = isGeneralChannel(channelId)
        ? `${spacePath}/read`
        : `${spacePath}/conversations/${encodeURIComponent(channelId)}/read`;
      return sendJson(path, "POST", seq === undefined ? {} : { seq });
    },
    async listThreads() {
      return unwrapArray(await requestJson(`${spacePath}/threads`), "threads");
    },
    async listInvitations() {
      return unwrapArray(await requestJson(`${spacePath}/invitations`), "invitations");
    },
    createInvitation: (input) =>
      sendJson(`${spacePath}/invitations`, "POST", {
        ...(input.email ? { email: input.email } : {}),
        ...(input.username ? { username: input.username } : {}),
      }),
    revokeInvitation: (inviteId) =>
      requestJson<void>(`${spacePath}/invitations/${encodeURIComponent(inviteId)}`, {
        method: "DELETE",
      }),
    async listJoinRequests() {
      return unwrapArray(
        await requestJson(`${spacePath}/join-requests`),
        "requests",
        "join_requests",
      );
    },
    decideJoinRequest: (userId, approve) =>
      sendJson(`${spacePath}/join-requests/${encodeURIComponent(userId)}`, "POST", { approve }),
    async listRoles() {
      return unwrapArray<SpaceRole>(await requestJson(`${spacePath}/roles`), "roles");
    },
    createRole: (input) => sendJson<SpaceRole>(`${spacePath}/roles`, "POST", input),
    updateRole: (roleId, input) =>
      sendJson<SpaceRole>(`${spacePath}/roles/${encodeURIComponent(roleId)}`, "PATCH", input),
    deleteRole: (roleId) =>
      requestJson<void>(`${spacePath}/roles/${encodeURIComponent(roleId)}`, { method: "DELETE" }),
    setMemberRoles: (userId, roleIds) =>
      sendJson(`${spacePath}/members/${encodeURIComponent(userId)}/roles`, "PUT", {
        role_ids: roleIds,
      }),
    removeMember: (userId) =>
      requestJson<void>(`${spacePath}/members/${encodeURIComponent(userId)}`, { method: "DELETE" }),
  };

  const owner = createOwnerClients({ requestJson, sendJson, unwrapArray });
  const projects = createProjectsClient({ spacePath, requestJson, sendJson, unwrapArray });

  return {
    artifacts,
    teams,
    projects,
    spaces,
    ...owner,
    forSpace(spaceId: string) {
      if (spaceId === options.spaceId) return this;
      return createDirectSpaceClients({ ...options, spaceId });
    },
  };
}
