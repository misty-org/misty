import { onRealtimeConnection, onRealtimeMessage } from "@/features/spaces";
import type { SpaceEventLike } from "./thread_events";
import { openJSON } from "./thread_seal";
import {
  applyLiveBody,
  dropLive,
  fetchMessageAt,
  findThreadPlace,
  forgetThread,
  loadChannel,
  patchThreadRow,
  refreshPins,
  refreshQueue,
  threadRowOf,
  useThreadStore,
} from "./thread_store";
import { claimOwnNext, connectionChanged, myId, stopAskedBy } from "./thread_runner";
import type { LiveBody, ThreadPlace } from "./thread_types";

let installed = false;
const openings = new Map<string, Promise<void>>();

const text = (value: unknown) => (typeof value === "string" ? value : "");
const number = (value: unknown) => (typeof value === "number" ? value : 0);

function channelOfConversation(conversationId: string) {
  return useThreadStore.getState().channels[conversationId]?.place;
}

function reloadChannel(conversationId: string) {
  const place = channelOfConversation(conversationId);
  if (place) void loadChannel(place);
}

export function handleThreadEvent(event: SpaceEventLike) {
  const payload = event.payload ?? {};
  const threadId = text(payload.thread_id);
  const conversationId = text(payload.conversation_id);
  const place = threadId ? findThreadPlace(threadId) : undefined;
  const loaded = threadId ? Boolean(useThreadStore.getState().threads[threadId]) : false;
  switch (event.type) {
    case "agent_thread.created":
      reloadChannel(conversationId);
      return;
    case "agent_thread.updated": {
      const removed = Array.isArray(payload.removed_user_ids) ? payload.removed_user_ids : [];
      if (removed.includes(myId())) forgetThread(threadId);
      reloadChannel(conversationId);
      return;
    }
    case "agent_thread.deleted":
      forgetThread(threadId);
      reloadChannel(conversationId);
      return;
    case "agent_thread.message":
    case "agent_thread.message_updated": {
      const seq = number(payload.seq);
      const row = threadRowOf(threadId);
      if (row && seq > row.last_seq) patchThreadRow(threadId, { last_seq: seq });
      if (place && loaded && seq) void fetchMessageAt(place, seq).catch(() => undefined);
      return;
    }
    case "agent_thread.queue_changed":
      if (place && loaded) void refreshQueue(place).catch(() => undefined);
      return;
    case "agent_thread.queue_next":
      if (place && text(payload.sender_user_id) === myId())
        void claimOwnNext(place, place.agentId, text(payload.entry_id));
      else if (place && loaded) void refreshQueue(place).catch(() => undefined);
      return;
    case "agent_thread.lease":
      patchThreadRow(threadId, { lease_user_id: text(payload.user_id) || null });
      if (!text(payload.user_id) && place && loaded) settleWatchedTurns(place);
      return;
    case "agent_thread.pinned":
    case "agent_thread.unpinned":
      if (place && loaded) void refreshPins(place).catch(() => undefined);
      return;
    case "read.agent_thread":
      patchThreadRow(threadId, { read_seq: number(payload.read_seq) });
      return;
  }
}

function settleWatchedTurns(place: ThreadPlace) {
  const entry = useThreadStore.getState().threads[place.threadId];
  if (!entry) return;
  for (const live of Object.values(entry.live)) {
    if (live.mine) continue;
    const stored = entry.messages.find((message) => message.nonce === live.nonce);
    const settle = () => dropLive(place.threadId, live.nonce);
    if (stored) void fetchMessageAt(place, stored.row.seq).catch(() => undefined).finally(settle);
    else settle();
  }
}

function receiveLive(message: Record<string, unknown>) {
  const threadId = text(message.thread_id);
  const nonce = text(message.turn_nonce);
  const sealed = text(message.sealed);
  const place = threadId ? findThreadPlace(threadId) : undefined;
  if (!place || !nonce || !sealed || !useThreadStore.getState().threads[threadId]) return;
  const userId = text(message.user_id);
  const previous = openings.get(threadId) ?? Promise.resolve();
  const next = previous
    .then(async () => {
      const body = await openJSON<LiveBody>(place, { kind: "live", nonce }, sealed);
      applyLiveBody(threadId, nonce, userId, body);
    })
    .catch(() => undefined);
  openings.set(threadId, next);
}

export function installThreadRuntime() {
  if (installed) return;
  installed = true;
  onRealtimeMessage("agent_turn_event", receiveLive);
  onRealtimeMessage("agent_stop", (message) =>
    stopAskedBy(text(message.thread_id), text(message.by_user_id)),
  );
  onRealtimeConnection(connectionChanged);
}

installThreadRuntime();
