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
): Promise<T> {
  const headers = new Headers(await readDeviceHeaders());
  return spacesGateway.get().spaceRequest<T>(path, {
    method,
    headers,
    ...(onCached ? { onCached } : {}),
    ...(body === undefined ? {} : { body: JSON.stringify(body) }),
  });
}

interface Body {
  body: unknown;
}

export const threadAPI = {
  list: (
    spaceId: string,
    channelId: string,
    onCached?: (value: { threads: AgentThreadRow[] }) => void,
  ) =>
    call<{ threads: AgentThreadRow[] }>(
      threadsPath(spaceId, channelId),
      "GET",
      undefined,
      onCached,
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
  ) => {
    const query = new URLSearchParams({ limit: String(limit) });
    if (before) query.set("before", String(before));
    return call<{ messages: AgentThreadMessageRow[] }>(
      `${threadPath(spaceId, channelId, threadId)}/messages?${query}`,
      "GET",
      undefined,
      onCached,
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
  editQueued: (spaceId: string, channelId: string, threadId: string, entryId: string, body: Body) =>
    call<AgentQueueEntryRow>(
      `${threadPath(spaceId, channelId, threadId)}/queue/${encodeURIComponent(entryId)}`,
      "PATCH",
      body,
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
    body: Body & { connection_id: string },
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
};
