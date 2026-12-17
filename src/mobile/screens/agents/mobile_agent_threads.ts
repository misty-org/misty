import { create } from "zustand";
import { readDeviceHeaders } from "@/api/client/device_headers";
import {
  onRealtimeMessage,
  realtimeConnectionId,
  sendRealtimeMessage,
} from "@/api/realtime/realtime_extras";
import {
  agentThreadEvent,
  decodeBody,
  personBody,
  spacesGateway,
  threadAPI,
  type PersonBody,
  type TurnBody,
} from "@/features/agents";
import { errorText } from "@/shared/lib/format";

export type MobileThreadRow = Awaited<ReturnType<typeof threadAPI.list>>["threads"][number];
export type MobileThreadMessageRow = Awaited<
  ReturnType<typeof threadAPI.messages>
>["messages"][number];
export type MobileQueueEntryRow = Awaited<ReturnType<typeof threadAPI.queue>>["entries"][number];
export type MobileTurnItem = TurnBody["items"][number];

export type MobileApprovalDecision =
  | { decision: "allow_once" }
  | { decision: "allow_thread" }
  | { decision: "allow_always" }
  | { decision: "deny" }
  | { decision: "deny_with_note"; note: string }
  | { decision: "cancel" };

export interface MobileOpenedMessage {
  row: MobileThreadMessageRow;
  nonce: string;
  text?: string;
  turn?: TurnBody;
}

export interface MobileOpenedQueueEntry {
  row: MobileQueueEntryRow;
  text: string;
}

export interface MobileLiveTurn {
  nonce: string;
  invocationId: string;
  userId: string;
  seq: number;
  items: Record<string, MobileTurnItem>;
  order: string[];
  text: string;
  stopRequested: boolean;
  stopRequestedAt?: number;
}

export interface MobileChannelMemoryFile {
  id: string;
  space_id: string;
  channel_id: string;
  owner_handle: string;
  name: string;
  path: string;
  content: string;
  updated_by: string;
  updated_by_name: string;
  updated_by_agent: string;
  version: number;
  updated_at: string;
}

export interface MobileChannelThreadsState {
  spaceId: string;
  channelId: string;
  threads: MobileThreadRow[];
  loaded: boolean;
  loading: boolean;
  error?: string;
}

export interface MobileThreadState {
  spaceId: string;
  channelId: string;
  threadId: string;
  messages: MobileOpenedMessage[];
  queue: MobileOpenedQueueEntry[];
  live: Record<string, MobileLiveTurn>;
  loaded: boolean;
  loading: boolean;
  hasOlder: boolean;
  error?: string;
}

interface MobileAgentThreadsStoreState {
  generation: number;
  drafts: Record<string, { threadId: string; text: string; nonce?: string; sending?: boolean }>;
  channels: Record<string, MobileChannelThreadsState>;
  threads: Record<string, MobileThreadState>;
  reset(): void;
}

export const useMobileAgentThreadsStore = create<MobileAgentThreadsStoreState>((set) => ({
  generation: 0,
  drafts: {},
  channels: {},
  threads: {},
  reset: () =>
    set((state) => ({ generation: state.generation + 1, drafts: {}, channels: {}, threads: {} })),
}));

const session = () => useMobileAgentThreadsStore.getState().generation;

const PAGE_SIZE = 50;
const ANSWER_TIMEOUT_MS = 10_000;
const refusalHandlers = new Map<string, (code: string) => void>();
let realtimeInstalled = false;

const REFUSED_MESSAGES: Record<string, string> = {
  forbidden: "You can't answer this agent's asks in this channel.",
  invalid: "Misty couldn't send that answer.",
  not_running: "That turn isn't running any more.",
};

function asString(value: unknown): string {
  return typeof value === "string" ? value : "";
}

function asNumber(value: unknown): number {
  return typeof value === "number" ? value : 0;
}

function isObject(value: unknown): value is Record<string, unknown> {
  return Boolean(value) && typeof value === "object" && !Array.isArray(value);
}

function parseTurnBody(raw: unknown): TurnBody | undefined {
  if (!isObject(raw) || !isObject(raw.message)) return undefined;
  const v = raw.v;
  if (v === 2) {
    const body = raw as unknown as TurnBody;
    return {
      ...body,
      items: Array.isArray(body.items) ? body.items : [],
    };
  }
  if (v === 1) {
    const message = raw.message as TurnBody["message"];
    const invocationId = asString(raw.invocationId);
    const items: MobileTurnItem[] = [];
    if (message.content) {
      items.push({
        id: `${invocationId || "turn"}:answer`,
        threadId: "",
        turnId: invocationId || "turn",
        ordinal: 1,
        status: raw.done ? "completed" : "running",
        type: "assistant_message",
        text: message.content,
        streaming: !raw.done,
      });
    }
    return {
      v: 2,
      invocationId,
      message,
      items,
      liveSeq: asNumber(raw.liveSeq),
      done: Boolean(raw.done),
    };
  }
  return undefined;
}

function openMessageRow(row: MobileThreadMessageRow): MobileOpenedMessage {
  const nonce = row.client_nonce || row.turn_nonce || row.id;
  if (row.kind === "person" || row.kind === "report") {
    const body = decodeBody<PersonBody>(row.body);
    return { row, nonce, text: body?.text ?? "" };
  }
  if (row.kind === "agent") {
    return { row, nonce, turn: parseTurnBody(row.body) };
  }
  return { row, nonce };
}

function openQueueRow(row: MobileQueueEntryRow): MobileOpenedQueueEntry {
  const body = decodeBody<PersonBody>(row.body);
  return { row, text: body?.text ?? "" };
}

function mergeMessages(
  existing: MobileOpenedMessage[],
  incoming: MobileOpenedMessage[],
): MobileOpenedMessage[] {
  const byId = new Map<string, MobileOpenedMessage>();
  for (const item of existing) byId.set(item.row.id, item);
  for (const item of incoming) byId.set(item.row.id, item);
  return [...byId.values()].sort((a, b) => a.row.seq - b.row.seq);
}

export function mobileThreadTitle(thread: MobileThreadRow | undefined): string {
  const trimmed = thread?.title?.trim();
  if (trimmed) return trimmed;
  return thread?.main ? "Main" : "New thread";
}

export async function loadMobileChannelThreads(spaceId: string, channelId: string) {
  const generation = session();
  useMobileAgentThreadsStore.setState((state) => {
    const current = state.channels[channelId];
    return {
      channels: {
        ...state.channels,
        [channelId]: {
          spaceId,
          channelId,
          threads: current?.threads ?? [],
          loaded: current?.loaded ?? false,
          loading: true,
          error: undefined,
        },
      },
    };
  });
  try {
    const { threads } = await threadAPI.list(spaceId, channelId);
    if (generation !== session()) return [];
    useMobileAgentThreadsStore.setState((state) => ({
      channels: {
        ...state.channels,
        [channelId]: {
          spaceId,
          channelId,
          threads,
          loaded: true,
          loading: false,
          error: undefined,
        },
      },
    }));
    return threads;
  } catch (reason) {
    if (generation !== session()) return [];
    const message = errorText(reason);
    useMobileAgentThreadsStore.setState((state) => {
      const current = state.channels[channelId];
      return {
        channels: {
          ...state.channels,
          [channelId]: {
            spaceId,
            channelId,
            threads: current?.threads ?? [],
            loaded: true,
            loading: false,
            error: message,
          },
        },
      };
    });
    return [];
  }
}

export async function loadMobileThread(spaceId: string, channelId: string, threadId: string) {
  const generation = session();
  useMobileAgentThreadsStore.setState((state) => {
    const current = state.threads[threadId];
    return {
      threads: {
        ...state.threads,
        [threadId]: {
          spaceId,
          channelId,
          threadId,
          messages: current?.messages ?? [],
          queue: current?.queue ?? [],
          live: current?.live ?? {},
          loaded: current?.loaded ?? false,
          loading: true,
          hasOlder: current?.hasOlder ?? false,
          error: undefined,
        },
      },
    };
  });
  try {
    const [{ messages: rawMessages }, { entries: rawQueue }] = await Promise.all([
      threadAPI.messages(spaceId, channelId, threadId, undefined, PAGE_SIZE),
      threadAPI.queue(spaceId, channelId, threadId),
    ]);
    if (generation !== session()) return;
    const messages = rawMessages.map(openMessageRow).sort((a, b) => a.row.seq - b.row.seq);
    const queue = rawQueue.map(openQueueRow).sort((a, b) => a.row.position - b.row.position);
    useMobileAgentThreadsStore.setState((state) => {
      const current = state.threads[threadId];
      return {
        threads: {
          ...state.threads,
          [threadId]: {
            spaceId,
            channelId,
            threadId,
            messages,
            queue,
            live: current?.live ?? {},
            loaded: true,
            loading: false,
            hasOlder: rawMessages.length >= PAGE_SIZE,
            error: undefined,
          },
        },
      };
    });
    const lastSeq = messages[messages.length - 1]?.row.seq ?? 0;
    if (lastSeq > 0) {
      void threadAPI.read(spaceId, channelId, threadId, lastSeq).catch(() => undefined);
    }
  } catch (reason) {
    if (generation !== session()) return;
    const message = errorText(reason);
    useMobileAgentThreadsStore.setState((state) => {
      const current = state.threads[threadId];
      return {
        threads: {
          ...state.threads,
          [threadId]: {
            spaceId,
            channelId,
            threadId,
            messages: current?.messages ?? [],
            queue: current?.queue ?? [],
            live: current?.live ?? {},
            loaded: true,
            loading: false,
            hasOlder: current?.hasOlder ?? false,
            error: message,
          },
        },
      };
    });
  }
}

export async function loadOlderMobileMessages(
  spaceId: string,
  channelId: string,
  threadId: string,
) {
  const current = useMobileAgentThreadsStore.getState().threads[threadId];
  const generation = session();
  const oldest = current?.messages[0]?.row.seq;
  if (!oldest) return;
  const { messages: rawMessages } = await threadAPI.messages(
    spaceId,
    channelId,
    threadId,
    oldest,
    PAGE_SIZE,
  );
  const opened = rawMessages.map(openMessageRow);
  if (generation !== session()) return;
  useMobileAgentThreadsStore.setState((state) => {
    const entry = state.threads[threadId];
    if (!entry) return state;
    return {
      threads: {
        ...state.threads,
        [threadId]: {
          ...entry,
          messages: mergeMessages(entry.messages, opened),
          hasOlder: rawMessages.length >= PAGE_SIZE,
        },
      },
    };
  });
}

export async function refreshMobileQueue(spaceId: string, channelId: string, threadId: string) {
  const generation = session();
  const { entries } = await threadAPI.queue(spaceId, channelId, threadId);
  if (generation !== session()) return;
  const queue = entries.map(openQueueRow).sort((a, b) => a.row.position - b.row.position);
  useMobileAgentThreadsStore.setState((state) => {
    const entry = state.threads[threadId];
    if (!entry) return state;
    return {
      threads: {
        ...state.threads,
        [threadId]: { ...entry, queue },
      },
    };
  });
}

export async function createMobileThread(
  spaceId: string,
  channelId: string,
  choice: { title: string; open: boolean; members: string[] },
): Promise<MobileThreadRow> {
  const generation = session();
  const trimmed = choice.title.trim().slice(0, 200);
  const created = await threadAPI.create(spaceId, channelId, {
    open: choice.open,
    ...(trimmed ? { title: trimmed } : {}),
    ...(choice.open ? {} : { members: choice.members }),
  });
  if (generation === session()) await loadMobileChannelThreads(spaceId, channelId);
  return created;
}

export async function renameMobileThread(
  spaceId: string,
  channelId: string,
  threadId: string,
  title: string,
) {
  const generation = session();
  await threadAPI.update(spaceId, channelId, threadId, {
    title: title.trim().slice(0, 200),
  });
  if (generation === session()) await loadMobileChannelThreads(spaceId, channelId);
}

function forgetMobileThread(threadId: string) {
  useMobileAgentThreadsStore.setState((state) => {
    const threads = { ...state.threads };
    delete threads[threadId];
    const drafts = Object.fromEntries(
      Object.entries(state.drafts).filter(([, draft]) => draft.threadId !== threadId),
    );
    return { threads, drafts };
  });
}

export async function deleteMobileThread(spaceId: string, channelId: string, threadId: string) {
  const generation = session();
  await threadAPI.remove(spaceId, channelId, threadId);
  if (generation !== session()) return;
  forgetMobileThread(threadId);
  await loadMobileChannelThreads(spaceId, channelId);
}

export async function sendMobileThreadMessage(
  spaceId: string,
  channelId: string,
  threadId: string,
  text: string,
  targetDeviceId?: string,
  nonce: string = `msg_${crypto.randomUUID()}`,
) {
  const generation = session();
  const body: PersonBody = { v: 1, text };
  const sent = await threadAPI.send(spaceId, channelId, threadId, {
    body,
    client_nonce: nonce,
    ...(targetDeviceId ? { target_device_id: targetDeviceId } : {}),
    connection_id: realtimeConnectionId() || "mobile",
  });
  if (generation !== session()) return sent;
  if (sent.message) {
    const opened = openMessageRow(sent.message);
    useMobileAgentThreadsStore.setState((state) => {
      const entry = state.threads[threadId];
      if (!entry) return state;
      return {
        threads: {
          ...state.threads,
          [threadId]: { ...entry, messages: mergeMessages(entry.messages, [opened]) },
        },
      };
    });
  }
  if (sent.queued) {
    await refreshMobileQueue(spaceId, channelId, threadId).catch(() => undefined);
  }
  return sent;
}

export async function editMobileQueuedMessage(
  spaceId: string,
  channelId: string,
  threadId: string,
  entryId: string,
  text: string,
  previous?: unknown,
) {
  const body = personBody(text, previous);
  const generation = session();
  await threadAPI.editQueued(spaceId, channelId, threadId, entryId, { body });
  if (generation !== session()) return;
  await refreshMobileQueue(spaceId, channelId, threadId);
}

export async function withdrawMobileQueuedMessage(
  spaceId: string,
  channelId: string,
  threadId: string,
  entryId: string,
) {
  const generation = session();
  await threadAPI.withdrawQueued(spaceId, channelId, threadId, entryId);
  if (generation !== session()) return;
  await refreshMobileQueue(spaceId, channelId, threadId);
}

export function stopMobileTurn(threadId: string, force = false): boolean {
  const sent = sendRealtimeMessage(
    force
      ? { type: "agent_stop", thread_id: threadId, force: true }
      : { type: "agent_stop", thread_id: threadId },
  );
  if (sent) {
    useMobileAgentThreadsStore.setState((state) => {
      const entry = state.threads[threadId];
      if (!entry) return state;
      const live: Record<string, MobileLiveTurn> = {};
      for (const [nonce, turn] of Object.entries(entry.live)) {
        live[nonce] = {
          ...turn,
          stopRequested: true,
          stopRequestedAt: turn.stopRequestedAt ?? Date.now(),
        };
      }
      return {
        threads: {
          ...state.threads,
          [threadId]: { ...entry, live },
        },
      };
    });
  }
  return sent;
}

function isRequestResolved(threadId: string, requestId: string): boolean {
  const entry = useMobileAgentThreadsStore.getState().threads[threadId];
  if (!entry) return true;
  const turns = Object.values(entry.live);
  if (!turns.length) return true;
  for (const turn of turns) {
    for (const item of Object.values(turn.items)) {
      if (item.type === "approval_request" && item.requestId === requestId) {
        return Boolean(item.answer) || item.status === "completed" || item.status === "cancelled";
      }
      if (
        item.type === "proposed_plan" &&
        item.review.state === "waiting" &&
        item.review.requestId === requestId
      ) {
        return false;
      }
    }
  }
  return true;
}

export async function answerMobileTurn(
  threadId: string,
  requestId: string,
  decision: MobileApprovalDecision,
): Promise<void> {
  const key = `${threadId} ${requestId}`;
  return new Promise<void>((resolve, reject) => {
    let settled = false;
    let unwatch = () => {};
    const finish = (error?: string) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      if (refusalHandlers.get(key) === onRefused) refusalHandlers.delete(key);
      unwatch();
      if (error) reject(new Error(error));
      else resolve();
    };
    const onRefused = (code: string) => finish(REFUSED_MESSAGES[code] ?? REFUSED_MESSAGES.invalid);
    const timer = setTimeout(
      () => finish("Your answer didn't reach the agent. Try again."),
      ANSWER_TIMEOUT_MS,
    );
    refusalHandlers.set(key, onRefused);
    unwatch = useMobileAgentThreadsStore.subscribe(() => {
      if (isRequestResolved(threadId, requestId)) finish();
    });
    const sent = sendRealtimeMessage({
      type: "agent_answer",
      thread_id: threadId,
      request_id: requestId,
      decision,
    });
    if (!sent) finish("You're offline, so your answer wasn't sent.");
  });
}

function applyLiveEvent(message: Record<string, unknown>) {
  const threadId = asString(message.thread_id);
  const nonce = asString(message.turn_nonce);
  const rawEvent = message.event;
  if (!threadId || !nonce || !isObject(rawEvent)) return;
  const state = useMobileAgentThreadsStore.getState();
  const entry = state.threads[threadId];
  if (!entry) return;
  const seq = asNumber(rawEvent.seq);
  const existing = entry.live[nonce];
  if (existing && seq > 0 && seq <= existing.seq) return;
  const items: Record<string, MobileTurnItem> = existing ? { ...existing.items } : {};
  const order: string[] = existing ? [...existing.order] : [];
  const upserts = Array.isArray(rawEvent.upserts) ? rawEvent.upserts : [];
  for (const rawItem of upserts) {
    if (!isObject(rawItem) || typeof rawItem.id !== "string") continue;
    const item = rawItem as unknown as MobileTurnItem;
    if (!(item.id in items)) order.push(item.id);
    items[item.id] = item;
  }
  const deltas = Array.isArray(rawEvent.deltas) ? rawEvent.deltas : [];
  for (const rawDelta of deltas) {
    if (!isObject(rawDelta) || typeof rawDelta.itemId !== "string") continue;
    const item = items[rawDelta.itemId];
    const chunk = asString(rawDelta.chunk);
    const field = asString(rawDelta.field);
    if (!item || !chunk) continue;
    if (field === "text" && item.type === "assistant_message") {
      items[item.id] = { ...item, text: item.text + chunk };
    } else if (field === "reasoning" && item.type === "reasoning") {
      items[item.id] = { ...item, text: item.text + chunk };
    } else if (field === "output" && item.type === "command") {
      items[item.id] = { ...item, output: (item.output ?? "") + chunk };
    } else if (field === "plan_markdown" && item.type === "proposed_plan") {
      items[item.id] = { ...item, markdown: item.markdown + chunk };
    }
  }
  let text = existing?.text ?? "";
  const events = Array.isArray(rawEvent.events) ? rawEvent.events : [];
  for (const ev of events) {
    if (isObject(ev) && ev.type === "text.delta" && typeof ev.delta === "string") {
      text += ev.delta;
    }
  }
  const nextTurn: MobileLiveTurn = {
    nonce,
    invocationId: asString(rawEvent.invocationId) || existing?.invocationId || nonce,
    userId: asString(message.user_id) || existing?.userId || "",
    seq: Math.max(seq, existing?.seq ?? 0),
    items,
    order,
    text,
    stopRequested: existing?.stopRequested ?? false,
    stopRequestedAt: existing?.stopRequestedAt,
  };
  useMobileAgentThreadsStore.setState((prev) => {
    const current = prev.threads[threadId];
    if (!current) return prev;
    return {
      threads: {
        ...prev.threads,
        [threadId]: {
          ...current,
          live: { ...current.live, [nonce]: nextTurn },
        },
      },
    };
  });
}

function handleThreadWindowEvent(event: Event) {
  const detail = (event as CustomEvent<{ type?: string; payload?: Record<string, unknown> }>)
    .detail;
  if (!detail?.type) return;
  const payload = detail.payload ?? {};
  const threadId = asString(payload.thread_id);
  const conversationId = asString(payload.conversation_id);
  const state = useMobileAgentThreadsStore.getState();
  const channel = conversationId ? state.channels[conversationId] : undefined;
  const thread = threadId ? state.threads[threadId] : undefined;
  switch (detail.type) {
    case "agent_thread.created":
    case "agent_thread.updated":
      if (channel) void loadMobileChannelThreads(channel.spaceId, channel.channelId);
      return;
    case "agent_thread.deleted":
      if (threadId) forgetMobileThread(threadId);
      if (channel) void loadMobileChannelThreads(channel.spaceId, channel.channelId);
      return;
    case "agent_thread.message":
    case "agent_thread.message_updated":
      if (thread) void loadMobileThread(thread.spaceId, thread.channelId, thread.threadId);
      return;
    case "agent_thread.queue_changed":
    case "agent_thread.queue_next":
      if (thread)
        void refreshMobileQueue(thread.spaceId, thread.channelId, thread.threadId).catch(
          () => undefined,
        );
      return;
    case "agent_thread.lease": {
      const leaseUserId = asString(payload.user_id) || null;
      useMobileAgentThreadsStore.setState((prev) => {
        const channels = { ...prev.channels };
        let changed = false;
        for (const [id, ch] of Object.entries(channels)) {
          if (!ch.threads.some((item) => item.id === threadId)) continue;
          changed = true;
          channels[id] = {
            ...ch,
            threads: ch.threads.map((item) =>
              item.id === threadId ? { ...item, lease_user_id: leaseUserId } : item,
            ),
          };
        }
        return changed ? { channels } : prev;
      });
      if (!leaseUserId && thread) {
        useMobileAgentThreadsStore.setState((prev) => {
          const current = prev.threads[threadId];
          if (!current) return prev;
          return {
            threads: {
              ...prev.threads,
              [threadId]: { ...current, live: {} },
            },
          };
        });
        void loadMobileThread(thread.spaceId, thread.channelId, thread.threadId);
      }
      return;
    }
    case "read.agent_thread": {
      const readSeq = asNumber(payload.read_seq);
      useMobileAgentThreadsStore.setState((prev) => {
        const channels = { ...prev.channels };
        let changed = false;
        for (const [id, ch] of Object.entries(channels)) {
          if (!ch.threads.some((item) => item.id === threadId)) continue;
          changed = true;
          channels[id] = {
            ...ch,
            threads: ch.threads.map((item) =>
              item.id === threadId ? { ...item, read_seq: readSeq } : item,
            ),
          };
        }
        return changed ? { channels } : prev;
      });
      return;
    }
  }
}

export function installMobileThreadRealtime() {
  if (realtimeInstalled) return;
  realtimeInstalled = true;
  window.addEventListener(agentThreadEvent, handleThreadWindowEvent);
  onRealtimeMessage("agent_turn_event", applyLiveEvent);
  onRealtimeMessage("agent_answer_refused", (message) => {
    const threadId = asString(message.thread_id);
    const requestId = asString(message.request_id);
    const code = asString(message.code);
    if (threadId && requestId) refusalHandlers.get(`${threadId} ${requestId}`)?.(code);
  });
}

const memoryPath = (spaceId: string, channelId: string) =>
  `/spaces/${encodeURIComponent(spaceId)}/conversations/${encodeURIComponent(channelId)}/memory`;

async function memoryCall<T>(path: string, method = "GET", body?: unknown): Promise<T> {
  const headers = new Headers(await readDeviceHeaders());
  return spacesGateway.get().spaceRequest<T>(path, {
    method,
    headers,
    ...(body === undefined ? {} : { body: JSON.stringify(body) }),
  });
}

export async function listMobileChannelMemory(
  spaceId: string,
  channelId: string,
): Promise<MobileChannelMemoryFile[]> {
  const res = await memoryCall<{ files?: MobileChannelMemoryFile[] }>(
    memoryPath(spaceId, channelId),
  );
  return res.files ?? [];
}

export async function saveMobileChannelMemory(
  spaceId: string,
  channelId: string,
  body: {
    owner_handle: string;
    name: string;
    content: string;
    expected_version?: number;
  },
): Promise<MobileChannelMemoryFile> {
  const res = await memoryCall<{ file: MobileChannelMemoryFile }>(
    memoryPath(spaceId, channelId),
    "PUT",
    body,
  );
  return res.file;
}

export async function deleteMobileChannelMemory(
  spaceId: string,
  channelId: string,
  ownerHandle: string,
  name: string,
): Promise<void> {
  const query = new URLSearchParams({ name });
  if (ownerHandle) query.set("owner", ownerHandle);
  await memoryCall<void>(`${memoryPath(spaceId, channelId)}?${query.toString()}`, "DELETE");
}
