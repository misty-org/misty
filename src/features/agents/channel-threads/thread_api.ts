import type { EditStamp, HoldRequest, HoldResponse } from "./queued_edit_lease";
import { readAPISessionGeneration } from "@/api/client/session";
import { readDeviceHeaders } from "@/api/client/device_headers";
import { spacesGateway } from "@/features/agents/spaces-gateway/spaces_gateway";
import type {
  AgentQueueEntryRow,
  AgentSent,
  AgentThreadMessageRow,
  AgentThreadPin,
  AgentThreadRow,
  AgentThreadSessionRow,
  AgentTurnStored,
} from "./thread_types";

const threadsPath = (spaceId: string, channelId: string) =>
  `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(channelId)}/agent-threads`;

const threadPath = (spaceId: string, channelId: string, threadId: string) =>
  `${threadsPath(spaceId, channelId)}/${encodeURIComponent(threadId)}`;

async function call<T>(
  path: string,
  method = "GET",
  body?: unknown,
  onCached?: (value: T) => void,
  signal?: AbortSignal,
  current?: () => boolean,
): Promise<T> {
  const generation = signal && readAPISessionGeneration();
  const headers = new Headers(await readDeviceHeaders());
  signal?.throwIfAborted();
  if (signal && generation !== readAPISessionGeneration()) throw new Error("Session changed");
  if (current && !current()) throw new Error("The queue changed.");
  return spacesGateway.get().spaceRequest<T>(path, {
    method,
    headers,
    ...(onCached ? { onCached } : {}),
    ...(signal ? { signal, cache: "no-store" as const } : {}),
    ...(body === undefined ? {} : { body: JSON.stringify(body) }),
  });
}

type SteerRequest = EditStamp & { connection_id: string; message_id: string };

interface Body {
  body: unknown;
}

// Non-idempotent calls are not timed out by httpRequest. Keep the hold queue
// moving without replaying the PATCH, even when the connection never replies.
async function editCall<T>(
  path: string,
  method: "PATCH" | "POST",
  body: Body | HoldRequest | SteerRequest,
  current?: () => boolean,
) {
  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), 20_000);
  try {
    return await call<T>(path, method, body, undefined, controller.signal, current);
  } finally {
    clearTimeout(timeout);
  }
}

export const threadAPI = {
  list: (
    spaceId: string,
    channelId: string,
    onCached?: (value: { threads: AgentThreadRow[] }) => void,
    signal?: AbortSignal,
  ) =>
    call<{ threads: AgentThreadRow[] }>(
      threadsPath(spaceId, channelId),
      "GET",
      undefined,
      onCached,
      signal,
    ),
  create: (
    spaceId: string,
    channelId: string,
    body: { open: boolean; members?: string[]; title?: string },
  ) => call<AgentThreadRow>(threadsPath(spaceId, channelId), "POST", body),
  update: (
    spaceId: string,
    channelId: string,
    threadId: string,
    body: { open?: boolean; title?: string },
  ) => call<AgentThreadRow>(threadPath(spaceId, channelId, threadId), "PATCH", body),
  remove: (spaceId: string, channelId: string, threadId: string) =>
    call<void>(threadPath(spaceId, channelId, threadId), "DELETE"),
  setMember: (spaceId: string, channelId: string, threadId: string, userId: string, on: boolean) =>
    call<AgentThreadRow>(
      `${threadPath(spaceId, channelId, threadId)}/members/${encodeURIComponent(userId)}`,
      on ? "PUT" : "DELETE",
    ),
  messages: (
    spaceId: string,
    channelId: string,
    threadId: string,
    before?: number,
    limit = 50,
    onCached?: (value: { messages: AgentThreadMessageRow[] }) => void,
    signal?: AbortSignal,
  ) => {
    const query = new URLSearchParams({ limit: String(limit) });
    if (before) query.set("before", String(before));
    return call<{ messages: AgentThreadMessageRow[] }>(
      `${threadPath(spaceId, channelId, threadId)}/messages?${query}`,
      "GET",
      undefined,
      onCached,
      signal,
    );
  },
  send: (
    spaceId: string,
    channelId: string,
    threadId: string,
    body: Body & { client_nonce: string; connection_id: string; target_device_id?: string },
  ) => call<AgentSent>(`${threadPath(spaceId, channelId, threadId)}/messages`, "POST", body),
  postTurn: (
    spaceId: string,
    channelId: string,
    threadId: string,
    body: Body & { turn_nonce: string; connection_id: string; reply_to?: string; done: boolean },
  ) => call<AgentTurnStored>(`${threadPath(spaceId, channelId, threadId)}/turns`, "POST", body),
  patchTurn: (
    spaceId: string,
    channelId: string,
    threadId: string,
    messageId: string,
    body: Body & { turn_nonce: string; connection_id: string; done: boolean },
  ) =>
    call<AgentTurnStored>(
      `${threadPath(spaceId, channelId, threadId)}/turns/${encodeURIComponent(messageId)}`,
      "PATCH",
      body,
    ),
  lease: (spaceId: string, channelId: string, threadId: string, connectionId: string) =>
    call<{ lease: boolean }>(`${threadPath(spaceId, channelId, threadId)}/lease`, "POST", {
      connection_id: connectionId,
    }),
  move: (
    spaceId: string,
    channelId: string,
    threadId: string,
    body: {
      client_nonce: string;
      to_turn_nonce: string;
      folder_version: number;
      connection_id: string;
    },
  ) =>
    call<{ message: AgentThreadMessageRow }>(
      `${threadPath(spaceId, channelId, threadId)}/moves`,
      "POST",
      body,
    ),
  release: (spaceId: string, channelId: string, threadId: string, connectionId: string) =>
    call<void>(`${threadPath(spaceId, channelId, threadId)}/release`, "POST", {
      connection_id: connectionId,
    }),
  session: (spaceId: string, channelId: string, threadId: string) =>
    call<AgentThreadSessionRow>(`${threadPath(spaceId, channelId, threadId)}/session`),
  putSession: (
    spaceId: string,
    channelId: string,
    threadId: string,
    body: Body & { version: number; expected: number; connection_id: string },
  ) =>
    call<{ version: number }>(`${threadPath(spaceId, channelId, threadId)}/session`, "PUT", body),
  queue: (spaceId: string, channelId: string, threadId: string) =>
    call<{ entries: AgentQueueEntryRow[] }>(`${threadPath(spaceId, channelId, threadId)}/queue`),
  holdQueuedEdit: (
    spaceId: string,
    channelId: string,
    threadId: string,
    entryId: string,
    body: HoldRequest,
    current?: () => boolean,
  ) =>
    editCall<HoldResponse>(
      `${threadPath(spaceId, channelId, threadId)}/queue/${encodeURIComponent(entryId)}/edit-hold`,
      "POST",
      body,
      current,
    ),
  takeQueuedSteering: (
    spaceId: string,
    channelId: string,
    threadId: string,
    entryId: string,
    body: SteerRequest,
    current: () => boolean,
  ) =>
    editCall<AgentThreadMessageRow>(
      `${threadPath(spaceId, channelId, threadId)}/queue/${encodeURIComponent(entryId)}/steer`,
      "POST",
      body,
      current,
    ),
  editQueued: (
    spaceId: string,
    channelId: string,
    threadId: string,
    entryId: string,
    body: Body | (Body & EditStamp),
    current?: () => boolean,
  ) =>
    editCall<AgentQueueEntryRow>(
      `${threadPath(spaceId, channelId, threadId)}/queue/${encodeURIComponent(entryId)}`,
      "PATCH",
      body,
      current,
    ),
  reorderQueued: (
    spaceId: string,
    channelId: string,
    threadId: string,
    entryId: string,
    order: { position: number; destination_id: string; destination_position: number },
  ) =>
    call<void>(
      `${threadPath(spaceId, channelId, threadId)}/queue/${encodeURIComponent(entryId)}`,
      "PATCH",
      { order },
    ),
  withdrawQueued: (spaceId: string, channelId: string, threadId: string, entryId: string) =>
    call<void>(
      `${threadPath(spaceId, channelId, threadId)}/queue/${encodeURIComponent(entryId)}`,
      "DELETE",
    ),
  claim: (
    spaceId: string,
    channelId: string,
    threadId: string,
    entryId: string,
    body: Body & { connection_id: string; expected_revision?: string },
  ) =>
    call<AgentSent>(
      `${threadPath(spaceId, channelId, threadId)}/queue/${encodeURIComponent(entryId)}/claim`,
      "POST",
      body,
    ),
  read: (spaceId: string, channelId: string, threadId: string, seq: number) =>
    call<{ read_seq: number }>(`${threadPath(spaceId, channelId, threadId)}/read`, "POST", { seq }),
  pins: (spaceId: string, channelId: string, threadId: string) =>
    call<{ pins: AgentThreadPin[] }>(`${threadPath(spaceId, channelId, threadId)}/pins`),
  pin: (spaceId: string, channelId: string, threadId: string, messageId: string, on: boolean) =>
    call<void>(
      `${threadPath(spaceId, channelId, threadId)}/messages/${encodeURIComponent(messageId)}/pin`,
      on ? "PUT" : "DELETE",
    ),
  projectMembers: (spaceId: string, projectId: string) =>
    call<{ members: { user_id: string }[] }>(
      `/spaces/${encodeURIComponent(spaceId)}/projects/${encodeURIComponent(projectId)}/members`,
    ),
  promoteThreads: (
    spaceId: string,
    body: {
      name: string;
      threads: Array<{
        conversation_id: string;
        thread_id: string;
        agent_id: string;
        last_seq: number;
        session_version: number;
      }>;
    },
  ) =>
    call<{ project_id: string; space_id: string; thread_ids: string[] }>(
      `/spaces/${encodeURIComponent(spaceId)}/agent-threads/promote`,
      "POST",
      body,
    ),
};
