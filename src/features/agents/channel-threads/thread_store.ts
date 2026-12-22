import { create } from "zustand";
import { readAPIAccountId, readAPISessionGeneration } from "@/api/client/session";
import { threadAPI } from "./thread_api";
import { decodeBody } from "./thread_body";
import { noteThreadRecall } from "./thread_recall";
import { readTurnBody } from "@/features/agents/turns/turn_body";
import {
  applyTurnBatch,
  baseTurnItems,
  seedTurnItems,
} from "@/features/agents/turns/turn_items_store";
import { blankTurnMessage, reduceTurnMessage } from "./turn_reducer";
import { isActiveStoredTurn } from "./thread_conversation";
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
  ThreadPlace,
} from "./thread_types";

export interface ChannelPlace {
  spaceId: string;
  channelId: string;
  projectId: string;
  agentId: string;
}

export interface ChannelEntry {
  place: ChannelPlace;
  // Cached titles can paint the sidebar, but only a confirmed list may supply references.
  referenceSession?: { accountId: string; generation: number };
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
const queueRequests = new WeakMap<ThreadPlace, symbol>();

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

function titlesOf(threads: AgentThreadRow[]): Record<string, string> {
  return Object.fromEntries(threads.map((thread) => [thread.id, thread.title ?? ""]));
}

export async function loadChannel(given: ChannelPlace): Promise<void> {
  const session = { accountId: readAPIAccountId(), generation: readAPISessionGeneration() };
  const place: ChannelPlace = {
    spaceId: given.spaceId,
    channelId: given.channelId,
    projectId: given.projectId,
    agentId: given.agentId,
  };
  let freshApplied = false;
  const applyChannel = async (threads: AgentThreadRow[], fromCache: boolean) => {
    const rows = fromCache
      ? threads.map((thread) => ({
          ...thread,
          lease_user_id: null,
          run_message_id: null,
          run_sender_user_id: null,
          active_turn_id: null,
        }))
      : threads;
    const titles = titlesOf(rows);
    if (fromCache && freshApplied) return;
    if (!fromCache) freshApplied = true;
    useThreadStore.setState((state) => ({
      channels: {
        ...state.channels,
        [place.channelId]: {
          place,
          threads: rows,
          titles,
          loaded: true,
          referenceSession: fromCache ? undefined : session,
        },
      },
    }));
    if (!fromCache) reconcileChannelLive(rows);
  };
  try {
    const { threads } = await threadAPI.list(place.spaceId, place.channelId, (saved) => {
      if (!useThreadStore.getState().channels[place.channelId]?.loaded) {
        void applyChannel(saved.threads, true);
      }
    });
    await applyChannel(threads, false);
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

async function openRows(
  place: ThreadPlace,
  rows: AgentThreadMessageRow[],
): Promise<OpenedMessage[]> {
  return rows.map((row) => {
    const key = rowKey(row);
    const known = opened.get(key);
    if (known) return known;
    // Discussion never acknowledges a pending prompt or a live turn. A
    // supplied nonce may coincide with one from another participant.
    const nonce =
      row.kind === "comment"
        ? "comment:" + row.id
        : (row.kind === "agent" ? row.turn_nonce : row.client_nonce) || row.id;
    let result: OpenedMessage;
    if (row.kind === "move") {
      result = { row, nonce };
    } else if (row.kind === "person" || row.kind === "report" || row.kind === "comment") {
      const body = decodeBody<PersonBody>(row.body);
      result =
        body && typeof body.text === "string"
          ? { row, nonce, text: body.text }
          : { row, nonce, failed: true };
    } else {
      const turn = readTurnBody(row.body, place.threadId);
      if (turn) {
        result = { row, nonce, turn };
        if (turn.invocationId && turn.done) seedTurnItems(turn.invocationId, turn.items);
      } else {
        result = { row, nonce, failed: true };
      }
    }
    opened.set(key, result);
    return result;
  });
}

async function openRow(place: ThreadPlace, row: AgentThreadMessageRow): Promise<OpenedMessage> {
  const [result] = await openRows(place, [row]);
  return result;
}

function mergeMessages(current: OpenedMessage[], incoming: OpenedMessage[]): OpenedMessage[] {
  const byId = new Map(current.map((message) => [message.row.id, message]));
  for (const message of incoming) byId.set(message.row.id, message);
  return [...byId.values()].sort((a, b) => a.row.seq - b.row.seq);
}

function reconcileChannelLive(threads: AgentThreadRow[]) {
  const state = useThreadStore.getState();
  for (const thread of threads) {
    const entry = state.threads[thread.id];
    if (!entry) continue;
    if (!thread.lease_user_id) {
      for (const live of Object.values(entry.live)) {
        if (!live.mine) dropLive(thread.id, live.nonce);
      }
      continue;
    }
    for (const live of Object.values(entry.live)) {
      if (
        !live.mine &&
        thread.run_message_id &&
        live.replyTo &&
        live.replyTo !== thread.run_message_id
      ) {
        dropLive(thread.id, live.nonce);
      }
    }
    settleLiveFor(thread.id, entry.messages);
  }
}

function settleLiveFor(threadId: string, incoming: OpenedMessage[]) {
  for (const message of incoming) {
    if (message.row.kind !== "agent" || !message.turn) continue;
    const state = useThreadStore.getState();
    const live = state.threads[threadId]?.live[message.nonce];
    if (!isActiveStoredTurn(message.row, message.turn, rowIn(state, threadId))) {
      if (live && !live.mine) dropLive(threadId, message.nonce);
      continue;
    }
    if (live?.mine) continue;
    rebaseLive(threadId, message);
  }
}

export async function loadThread(place: ThreadPlace): Promise<void> {
  ensureThread(place);
  let freshApplied = false;
  const applyMessages = async (messages: AgentThreadMessageRow[], fromCache: boolean) => {
    const openedRows = await openRows(place, messages);
    if (fromCache && freshApplied) return;
    if (!fromCache) freshApplied = true;
    patchThread(place.threadId, (entry) => ({
      messages: mergeMessages(entry.messages, openedRows),
      pending: entry.pending.filter(
        (item) =>
          !openedRows.some(
            (message) => message.row.kind !== "comment" && message.nonce === item.nonce,
          ),
      ),
      hasOlder: messages.length >= pageSize,
      loaded: true,
      error: undefined,
    }));
    if (!fromCache) {
      settleLiveFor(place.threadId, openedRows);
      noteThreadRecall(place, openedRows);
    }
  };
  try {
    const { messages } = await threadAPI.messages(
      place.spaceId,
      place.channelId,
      place.threadId,
      undefined,
      pageSize,
      (saved) => {
        if (!useThreadStore.getState().threads[place.threadId]?.loaded) {
          void applyMessages(saved.messages, true);
        }
      },
    );
    await applyMessages(messages, false);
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
  const openedRows = await openRows(place, messages);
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
  const openedRows = await openRows(place, messages);
  rememberRows(place, openedRows);
}

export function rememberRows(place: ThreadPlace, openedRows: OpenedMessage[]) {
  patchThread(place.threadId, (entry) => ({
    messages: mergeMessages(entry.messages, openedRows),
    pending: entry.pending.filter(
      (pending) =>
        !openedRows.some(
          (message) => message.row.kind !== "comment" && message.nonce === pending.nonce,
        ),
    ),
  }));
  settleLiveFor(place.threadId, openedRows);
  noteThreadRecall(place, openedRows);
}

export async function rememberRow(place: ThreadPlace, row: AgentThreadMessageRow) {
  if (!useThreadStore.getState().threads[place.threadId]) return;
  rememberRows(place, [await openRow(place, row)]);
}

function openQueued(row: AgentQueueEntryRow): OpenedQueueEntry {
  const body = decodeBody<PersonBody>(row.body);
  return body && typeof body.text === "string"
    ? { row, text: body.text }
    : { row, text: "", failed: true };
}

export async function refreshQueue(place: ThreadPlace): Promise<void> {
  const scope = useThreadStore.getState().threads[place.threadId]?.place;
  if (!scope || scope.channelId !== place.channelId || scope.spaceId !== place.spaceId) return;
  const request = Symbol();
  queueRequests.set(scope, request);
  const { entries } = await threadAPI.queue(place.spaceId, place.channelId, place.threadId);
  // A socket refresh may overtake the mutation response. Never reapply stale
  // ordering, target devices or unread messages after a thread is reopened.
  if (
    queueRequests.get(scope) !== request ||
    useThreadStore.getState().threads[place.threadId]?.place !== scope
  )
    return;
  const queue = [...entries].sort((a, b) => a.position - b.position).map(openQueued);
  patchThread(place.threadId, (entry) => ({
    queue,
    pending: entry.pending.filter(
      (item) => !entries.some((queued) => queued.client_nonce === item.nonce),
    ),
  }));
  patchThreadRow(place.threadId, { queued: queue.length });
}

export async function refreshPins(place: ThreadPlace): Promise<void> {
  if (!useThreadStore.getState().threads[place.threadId]) return;
  const { pins } = await threadAPI.pins(place.spaceId, place.channelId, place.threadId);
  const openedPins = await openRows(
    place,
    pins.map((pin) => pin.message),
  );
  const pinned = pins.map((pin, index) => ({
    message: openedPins[index],
    pinnedAt: pin.pinned_at,
    pinnedBy: pin.pinned_by,
  }));
  patchThread(place.threadId, () => ({
    pins: Object.fromEntries(pins.map((pin) => [pin.message.id, pin.pinned_at])),
    pinned: pinned.sort((a, b) => b.pinnedAt.localeCompare(a.pinnedAt)),
    pinsLoaded: true,
  }));
}

export function addPending(threadId: string, nonce: string, text: string, fromComposer = false) {
  patchThread(threadId, (entry) => ({
    pending: [
      ...entry.pending.filter((item) => item.nonce !== nonce),
      { nonce, text, createdAt: new Date().toISOString(), fromComposer },
    ],
  }));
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
  applyTurnBatch(body.invocationId, body.upserts, body.deltas);
  setLive(threadId, {
    ...current,
    invocationId: body.invocationId,
    message: { ...message, invocationId: body.invocationId },
    seq: body.seq,
    batches: [
      ...current.batches,
      { seq: body.seq, events: body.events, upserts: body.upserts, deltas: body.deltas },
    ],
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
  baseTurnItems(turn.invocationId, turn.items);
  for (const batch of later)
    applyTurnBatch(turn.invocationId, batch.upserts ?? [], batch.deltas ?? []);
  setLive(threadId, {
    nonce: stored.nonce,
    invocationId: turn.invocationId,
    userId: stored.row.runner_user_id ?? stored.row.sender_user_id,
    mine: false,
    message,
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
