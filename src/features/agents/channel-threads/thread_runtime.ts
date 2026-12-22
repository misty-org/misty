import {
  onRealtimeConnection,
  onRealtimeMessage,
  realtimeConnectionId,
} from "@/api/realtime/realtime_extras";
import type { SpaceEventLike } from "./thread_events";
import { readLiveBody } from "@/features/agents/turns/turn_body";
import { watchTurnItems } from "@/features/agents/turns/turn_items_store";
import { receiveAnswer, receiveRefusal } from "./thread_answers";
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
import { watchHostRealtime } from "./host_realtime";
import {
  claimHostedNext,
  claimOwnNext,
  connectionChanged,
  hostConnectionChanged,
  hostLeaseLost,
  isOwnTurn,
  myId,
  stopAskedBy,
} from "./thread_runner";
import { publishDeviceReadiness, useChannelDevicesStore } from "./channel_hosting";
import { syncLoadedThreadsOnReconnect, syncThreadFolder } from "./thread_folder_sync";
import type { ThreadPlace } from "./thread_types";
import { isMobileApp } from "@/shared/platform/mobile";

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
      if (
        row &&
        ((event.space_id && row.space_id && event.space_id !== row.space_id) ||
          (conversationId && row.conversation_id && conversationId !== row.conversation_id))
      )
        return;
      if (row && seq > row.last_seq) patchThreadRow(threadId, { last_seq: seq });
      if (place && loaded && seq) void fetchMessageAt(place, seq).catch(() => undefined);
      return;
    }
    case "agent_thread.queue_changed":
      if (place && loaded) void refreshQueue(place).catch(() => undefined);
      return;
    case "channel.devices_changed": {
      const ch = text(payload.conversation_id) || conversationId;
      const spaceId = event.space_id || channelOfConversation(ch)?.spaceId || "";
      if (spaceId && ch)
        void useChannelDevicesStore
          .getState()
          .load(spaceId, ch)
          .catch(() => undefined);
      return;
    }
    case "agent_thread.queue_next":
      if (place && !isMobileApp()) {
        const target = text(payload.target_device_id);
        const entryId = text(payload.entry_id);
        if (target) {
          void claimHostedNext(place, place.agentId, entryId, target);
        } else if (text(payload.sender_user_id) === myId()) {
          void claimOwnNext(place, place.agentId, entryId);
        }
        if (loaded) void refreshQueue(place).catch(() => undefined);
      } else if (place && loaded) {
        void refreshQueue(place).catch(() => undefined);
      }
      return;
    case "agent_thread.lease": {
      const current = threadRowOf(threadId);
      if (
        current &&
        ((event.space_id && current.space_id && event.space_id !== current.space_id) ||
          (conversationId && current.conversation_id && conversationId !== current.conversation_id))
      )
        return;
      const holder = text(payload.user_id);
      patchThreadRow(threadId, {
        lease_user_id: holder || null,
        run_message_id: (holder && text(payload.run_message_id)) || null,
        run_sender_user_id: (holder && text(payload.run_sender_user_id)) || null,
        active_turn_id: null,
      });
      if (!holder && place && loaded) {
        settleWatchedTurns(place);
        void syncThreadFolder(place);
      }
      return;
    }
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
    if (stored)
      void fetchMessageAt(place, stored.row.seq)
        .catch(() => undefined)
        .finally(settle);
    else settle();
  }
  const pending = openings.get(place.threadId);
  if (pending) {
    void pending.finally(() => {
      if (threadRowOf(place.threadId)?.lease_user_id) return;
      const current = useThreadStore.getState().threads[place.threadId];
      if (!current) return;
      for (const live of Object.values(current.live)) {
        if (!live.mine) dropLive(place.threadId, live.nonce);
      }
    });
  }
}

function receiveLive(message: Record<string, unknown>) {
  const threadId = text(message.thread_id);
  const nonce = text(message.turn_nonce);
  const body = readLiveBody(message.event);
  const place = threadId ? findThreadPlace(threadId) : undefined;
  if (!place || !nonce || !body || !useThreadStore.getState().threads[threadId]) return;
  if (isOwnTurn(threadId, nonce)) return;
  const userId = text(message.user_id);
  const previous = openings.get(threadId) ?? Promise.resolve();
  const next = previous
    .then(() => applyLiveBody(threadId, nonce, userId, body))
    .catch(() => undefined);
  openings.set(threadId, next);
}

function receiveStop(frame: Record<string, unknown>) {
  stopAskedBy(text(frame.thread_id), text(frame.by_user_id), text(frame.message_id));
}

export function installThreadRuntime() {
  if (installed) return;
  installed = true;
  watchTurnItems();
  onRealtimeMessage("agent_turn_event", receiveLive);
  onRealtimeMessage("agent_stop", receiveStop);
  onRealtimeMessage("agent_answer", (message) =>
    receiveAnswer(
      text(message.thread_id),
      text(message.request_id),
      message.decision,
      text(message.by_user_id),
    ),
  );
  onRealtimeMessage("agent_answer_refused", (message) =>
    receiveRefusal(text(message.thread_id), text(message.request_id), text(message.code)),
  );
  if (realtimeConnectionId()) void publishDeviceReadiness(true);
  onRealtimeConnection((connectionId) => {
    connectionChanged(connectionId);
    syncLoadedThreadsOnReconnect();
    if (connectionId) void publishDeviceReadiness(true);
  });
  if (typeof window !== "undefined") {
    window.addEventListener("misty:engine-channels-changed", () => {
      void publishDeviceReadiness(true);
    });
    window.addEventListener("misty:spaces-resync", () => {
      for (const channel of Object.values(useThreadStore.getState().channels)) {
        if (channel.loaded) void loadChannel(channel.place);
      }
    });
  }
  watchHostRealtime({
    changed: (_current, previous) => hostConnectionChanged(previous),
    leaseLost: (place) => hostLeaseLost(place.threadId),
    message: (frame) => {
      if (frame.type === "agent_stop") receiveStop(frame);
      if (frame.type === "agent_answer")
        receiveAnswer(
          text(frame.thread_id),
          text(frame.request_id),
          frame.decision,
          text(frame.by_user_id),
        );
    },
  });
  window.addEventListener("online", syncLoadedThreadsOnReconnect);
}

installThreadRuntime();
