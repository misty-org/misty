import { create } from "zustand";
import {
  reduceEngineTurn,
  seedEngineTurn,
  blankEngineTurn,
  engineEvent,
} from "@/features/agents/conversations/view/engine/engine_turn_store";
import { threadAPI } from "./thread_api";
import { openJSON } from "./thread_seal";
import { noteThreadRecall } from "./thread_recall";
import { blankTurnMessage, reduceTurnMessage } from "./turn_reducer";
import type {
  AgentQueueEntryRow,
  AgentThreadMessageRow,
  AgentThreadRow,
  LiveBody,
  LiveTurn,
  OpenedMessage,
  OpenedQueueEntry,
  PendingSend,
  PersonBody,
  ThreadMetaBody,
  ThreadPlace,
  TurnBody,
} from "./thread_types";

export interface ChannelPlace {
  spaceId: string;
  channelId: string;
  projectId: string;
  agentId: string;
}

export interface ChannelEntry {
  place: ChannelPlace;
  threads: AgentThreadRow[];
  titles: Record<string, string>;
  loaded: boolean;
  error?: string;
}

export interface PinnedMessage {
  message: OpenedMessage;
  pinnedAt: string;
  pinnedBy: string;
}

export interface ThreadEntry {
  place: ThreadPlace;
  messages: OpenedMessage[];
  hasOlder: boolean;
  loaded: boolean;
  error?: string;
  queue: OpenedQueueEntry[];
  pins: Record<string, string>;
  pinned: PinnedMessage[];
  pinsLoaded: boolean;
  live: Record<string, LiveTurn>;
  pending: PendingSend[];
}

interface ThreadStoreState {
  channels: Record<string, ChannelEntry>;
  threads: Record<string, ThreadEntry>;
}

export const useThreadStore = create<ThreadStoreState>(() => ({ channels: {}, threads: {} }));

const pageSize = 50;
const opened = new Map<string, OpenedMessage>();
const openedQueue = new Map<string, OpenedQueueEntry>();
const openedTitles = new Map<string, string>();

const rowKey = (row: AgentThreadMessageRow) =>
  `${row.id}:${row.edited_at ?? ""}:${row.stopped_by ?? ""}`;

export const threadPlaceOf = (thread: AgentThreadRow, channel: ChannelPlace): ThreadPlace => ({
  ...channel,
  threadId: thread.id,
});

export function findThreadPlace(threadId: string): ThreadPlace | undefined {
  const state = useThreadStore.getState();
  const known = state.threads[threadId]?.place;
  if (known) return known;
  for (const channel of Object.values(state.channels))
    if (channel.threads.some((thread) => thread.id === threadId))
      return { ...channel.place, threadId };
  return undefined;
}

export function rowIn(
  state: { channels: Record<string, ChannelEntry> },
  threadId: string,
): AgentThreadRow | undefined {
  for (const channel of Object.values(state.channels)) {
    const found = channel.threads.find((thread) => thread.id === threadId);
    if (found) return found;
  }
  return undefined;
}

export const threadRowOf = (threadId: string) => rowIn(useThreadStore.getState(), threadId);

function patchThread(threadId: string, patch: (entry: ThreadEntry) => Partial<ThreadEntry>) {
  useThreadStore.setState((state) => {
    const entry = state.threads[threadId];
    if (!entry) return state;
    return { threads: { ...state.threads, [threadId]: { ...entry, ...patch(entry) } } };
  });
}

export function patchThreadRow(threadId: string, patch: Partial<AgentThreadRow>) {
  useThreadStore.setState((state) => {
    const channels = { ...state.channels };
    let changed = false;
    for (const [id, channel] of Object.entries(channels)) {
      if (!channel.threads.some((thread) => thread.id === threadId)) continue;
      changed = true;
      channels[id] = {
        ...channel,
        threads: channel.threads.map((thread) =>
          thread.id === threadId ? { ...thread, ...patch } : thread,
        ),
      };
    }
    return changed ? { channels } : state;
  });
}

function ensureThread(place: ThreadPlace): ThreadEntry {
  const existing = useThreadStore.getState().threads[place.threadId];
  if (existing) return existing;
  const entry: ThreadEntry = {
    place,
    messages: [],
    hasOlder: false,
    loaded: false,
    queue: [],
    pins: {},
    pinned: [],
    pinsLoaded: false,
    live: {},
    pending: [],
  };
  useThreadStore.setState((state) => ({ threads: { ...state.threads, [place.threadId]: entry } }));
  return entry;
}

async function openTitle(place: ThreadPlace, thread: AgentThreadRow): Promise<string> {
  if (!thread.sealed) return "";
  const key = `${thread.id}:${thread.updated_at}`;
  const known = openedTitles.get(key);
  if (known !== undefined) return known;
  const title = await openJSON<ThreadMetaBody>(place, { kind: "meta" }, thread.sealed)
    .then((body) => body.title || "")
    .catch(() => "");
  openedTitles.set(key, title);
  return title;
}

export async function loadChannel(given: ChannelPlace): Promise<void> {
  const place: ChannelPlace = {
    spaceId: given.spaceId,
    channelId: given.channelId,
    projectId: given.projectId,
    agentId: given.agentId,
  };
  try {
    const { threads } = await threadAPI.list(place.spaceId, place.channelId);
    const titles = Object.fromEntries(
      await Promise.all(
        threads.map(
          async (thread) =>
            [thread.id, await openTitle(threadPlaceOf(thread, place), thread)] as const,
        ),
      ),
    );
    useThreadStore.setState((state) => ({
      channels: {
        ...state.channels,
        [place.channelId]: { place, threads, titles, loaded: true },
      },
    }));
  } catch (error) {
    useThreadStore.setState((state) => ({
      channels: {
        ...state.channels,
        [place.channelId]: {
          place,
          threads: state.channels[place.channelId]?.threads ?? [],
          titles: state.channels[place.channelId]?.titles ?? {},
          loaded: true,
          error: error instanceof Error ? error.message : String(error),
        },
      },
    }));
  }
}

async function openRow(place: ThreadPlace, row: AgentThreadMessageRow): Promise<OpenedMessage> {
  const key = rowKey(row);
  const known = opened.get(key);
  if (known) return known;
  const nonce = (row.kind === "agent" ? row.turn_nonce : row.client_nonce) || row.id;
  let result: OpenedMessage;
  try {
    if (row.kind === "move") {
      result = { row, nonce };
    } else if (!row.sealed) {
      result = { row, nonce, failed: true };
    } else if (row.kind === "person") {
      const body = await openJSON<PersonBody>(place, { kind: "message", nonce }, row.sealed);
      result = { row, nonce, text: body.text };
    } else {
      const body = await openJSON<TurnBody>(place, { kind: "turn", nonce }, row.sealed);
      result = { row, nonce, turn: body };
      if (body.engine && body.invocationId && body.done)
        seedEngineTurn(body.invocationId, body.engine);
    }
  } catch {
    result = { row, nonce, failed: true };
  }
  opened.set(key, result);
  return result;
}

function mergeMessages(current: OpenedMessage[], incoming: OpenedMessage[]): OpenedMessage[] {
  const byId = new Map(current.map((message) => [message.row.id, message]));
  for (const message of incoming) byId.set(message.row.id, message);
  return [...byId.values()].sort((a, b) => a.row.seq - b.row.seq);
}

function settleLiveFor(threadId: string, incoming: OpenedMessage[]) {
  for (const message of incoming) {
    if (message.row.kind !== "agent" || !message.turn) continue;
    const live = useThreadStore.getState().threads[threadId]?.live[message.nonce];
    if (message.turn.done) {
      if (live && !live.mine) dropLive(threadId, message.nonce);
      continue;
    }
    if (live?.mine) continue;
    rebaseLive(threadId, message);
  }
}

export async function loadThread(place: ThreadPlace): Promise<void> {
  ensureThread(place);
  try {
    const { messages } = await threadAPI.messages(
      place.spaceId,
      place.channelId,
      place.threadId,
      undefined,
      pageSize,
    );
    const openedRows = await Promise.all(messages.map((row) => openRow(place, row)));
    patchThread(place.threadId, (entry) => ({
      messages: mergeMessages(entry.messages, openedRows),
      hasOlder: messages.length >= pageSize,
      loaded: true,
      error: undefined,
    }));
    settleLiveFor(place.threadId, openedRows);
    noteThreadRecall(place, openedRows);
    void refreshQueue(place);
    void refreshPins(place);
  } catch (error) {
    patchThread(place.threadId, () => ({
      loaded: true,
      error: error instanceof Error ? error.message : String(error),
    }));
  }
}

export async function loadOlder(place: ThreadPlace): Promise<void> {
  const entry = useThreadStore.getState().threads[place.threadId];
  const oldest = entry?.messages[0]?.row.seq;
  if (!entry?.hasOlder || !oldest) return;
  const { messages } = await threadAPI.messages(
    place.spaceId,
    place.channelId,
    place.threadId,
    oldest,
    pageSize,
  );
  const openedRows = await Promise.all(messages.map((row) => openRow(place, row)));
  patchThread(place.threadId, (current) => ({
    messages: mergeMessages(current.messages, openedRows),
    hasOlder: messages.length >= pageSize,
  }));
  noteThreadRecall(place, openedRows);
}

export async function fetchMessageAt(place: ThreadPlace, seq: number): Promise<void> {
  if (!useThreadStore.getState().threads[place.threadId]) return;
  const { messages } = await threadAPI.messages(
    place.spaceId,
    place.channelId,
    place.threadId,
    seq + 1,
    1,
  );
  const openedRows = await Promise.all(messages.map((row) => openRow(place, row)));
  rememberRows(place, openedRows);
}

export function rememberRows(place: ThreadPlace, openedRows: OpenedMessage[]) {
  patchThread(place.threadId, (entry) => ({
    messages: mergeMessages(entry.messages, openedRows),
    pending: entry.pending.filter(
      (pending) => !openedRows.some((message) => message.nonce === pending.nonce),
    ),
  }));
  settleLiveFor(place.threadId, openedRows);
  noteThreadRecall(place, openedRows);
}

export async function rememberRow(place: ThreadPlace, row: AgentThreadMessageRow) {
  if (!useThreadStore.getState().threads[place.threadId]) return;
  rememberRows(place, [await openRow(place, row)]);
}

async function openQueued(place: ThreadPlace, row: AgentQueueEntryRow): Promise<OpenedQueueEntry> {
  const key = `${row.id}:${row.edited_at ?? ""}`;
  const known = openedQueue.get(key);
  if (known) return known;
  const result = await openJSON<PersonBody>(
    place,
    { kind: "queue", nonce: row.client_nonce },
    row.sealed,
  )
    .then((body) => ({ row, text: body.text }))
    .catch(() => ({ row, text: "", failed: true }));
  openedQueue.set(key, result);
  return result;
}

export async function refreshQueue(place: ThreadPlace): Promise<void> {
  if (!useThreadStore.getState().threads[place.threadId]) return;
  const { entries } = await threadAPI.queue(place.spaceId, place.channelId, place.threadId);
  const queue = await Promise.all(
    [...entries].sort((a, b) => a.position - b.position).map((row) => openQueued(place, row)),
  );
  patchThread(place.threadId, () => ({ queue }));
  patchThreadRow(place.threadId, { queued: queue.length });
}

export async function refreshPins(place: ThreadPlace): Promise<void> {
  if (!useThreadStore.getState().threads[place.threadId]) return;
  const { pins } = await threadAPI.pins(place.spaceId, place.channelId, place.threadId);
  const pinned = await Promise.all(
    pins.map(async (pin) => ({
      message: await openRow(place, pin.message),
      pinnedAt: pin.pinned_at,
      pinnedBy: pin.pinned_by,
    })),
  );
  patchThread(place.threadId, () => ({
    pins: Object.fromEntries(pins.map((pin) => [pin.message.id, pin.pinned_at])),
    pinned: pinned.sort((a, b) => b.pinnedAt.localeCompare(a.pinnedAt)),
    pinsLoaded: true,
  }));
}

export function addPending(threadId: string, pending: PendingSend) {
  patchThread(threadId, (entry) => ({ pending: [...entry.pending, pending] }));
}

export function settlePending(threadId: string, nonce: string, failed?: string) {
  patchThread(threadId, (entry) => ({
    pending: failed
      ? entry.pending.map((item) => (item.nonce === nonce ? { ...item, failed } : item))
      : entry.pending.filter((item) => item.nonce !== nonce),
  }));
}

export function setLive(threadId: string, live: LiveTurn) {
  patchThread(threadId, (entry) => ({ live: { ...entry.live, [live.nonce]: live } }));
}

export function dropLive(threadId: string, nonce: string) {
  patchThread(threadId, (entry) => {
    if (!entry.live[nonce]) return {};
    const live = { ...entry.live };
    delete live[nonce];
    return { live };
  });
}

function feedEngine(engine: LiveTurn["engine"], events: LiveBody["events"]) {
  const engineEvents = events.filter((event) => engineEvent(event.type));
  if (!engineEvents.length) return engine;
  return engineEvents.reduce(reduceEngineTurn, engine ?? blankEngineTurn());
}

export function applyLiveBody(threadId: string, nonce: string, userId: string, body: LiveBody) {
  const entry = useThreadStore.getState().threads[threadId];
  if (!entry) return;
  const stored = entry.messages.find((message) => message.nonce === nonce);
  if (stored?.turn?.done) return;
  const current: LiveTurn = entry.live[nonce] ?? {
    nonce,
    invocationId: body.invocationId,
    userId,
    mine: false,
    message: blankTurnMessage(nonce, body.createdAt),
    seq: 0,
    batches: [],
  };
  if (current.mine || body.seq <= current.seq) return;
  const message = body.events.reduce(reduceTurnMessage, current.message);
  const engine = feedEngine(current.engine, body.events);
  if (engine) seedEngineTurn(body.invocationId, engine);
  setLive(threadId, {
    ...current,
    invocationId: body.invocationId,
    message: { ...message, invocationId: body.invocationId },
    engine,
    seq: body.seq,
    batches: [...current.batches, { seq: body.seq, events: body.events }],
  });
}

function rebaseLive(threadId: string, stored: OpenedMessage) {
  const turn = stored.turn;
  if (!turn) return;
  const entry = useThreadStore.getState().threads[threadId];
  const current = entry?.live[stored.nonce];
  const later = (current?.batches ?? []).filter((batch) => batch.seq > turn.liveSeq);
  const base = {
    ...blankTurnMessage(stored.nonce, turn.message.createdAt || stored.row.created_at),
    ...turn.message,
    id: stored.nonce,
    invocationId: turn.invocationId,
  };
  const message = later.flatMap((batch) => batch.events).reduce(reduceTurnMessage, base);
  const engine = feedEngine(
    turn.engine,
    later.flatMap((batch) => batch.events),
  );
  if (engine) seedEngineTurn(turn.invocationId, engine);
  setLive(threadId, {
    nonce: stored.nonce,
    invocationId: turn.invocationId,
    userId: stored.row.runner_user_id ?? stored.row.sender_user_id,
    mine: false,
    message,
    engine,
    seq: Math.max(turn.liveSeq, ...later.map((batch) => batch.seq)),
    batches: later,
    replyTo: stored.row.reply_to ?? undefined,
  });
}

export function forgetThread(threadId: string) {
  useThreadStore.setState((state) => {
    if (!state.threads[threadId]) return state;
    const threads = { ...state.threads };
    delete threads[threadId];
    return { threads };
  });
}
