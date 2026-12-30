import { useEffect, useRef } from "react";
import {
  onRealtimeOpen,
  spaceSharedWorkspaceEvent,
  spacesResyncEvent,
  type SpaceEvent,
} from "@/features/spaces";
import {
  sharedWorkspaceReactionTopic,
  sharedWorkspaceTopic,
  sharedWorkspaceTypingTopic,
  type SharedTurnReaction,
} from "@misty/work/spaces/shared_workspaces";

/** What the server says changed. Without ids, anything may have. */
export interface SharedChange {
  workspaceId?: string;
  chatId?: string;
  turnId?: string;
}

export interface SharedReactionEvent {
  workspaceId: string;
  chatId: string;
  turnId: string;
  userId: string;
  emoji: string;
  added: boolean;
  reactions?: SharedTurnReaction[];
}

export interface SharedTypingEvent {
  workspaceId: string;
  chatId: string;
  userId: string;
  active: boolean;
}

const text = (value: unknown) => (typeof value === "string" && value ? value : undefined);

function parseReactions(raw: unknown): SharedTurnReaction[] | undefined {
  if (!Array.isArray(raw)) return undefined;
  const parsed: SharedTurnReaction[] = [];
  for (const item of raw) {
    if (!item || typeof item !== "object") continue;
    const record = item as Record<string, unknown>;
    const emoji = text(record.emoji);
    if (!emoji) continue;
    const userIds = Array.isArray(record.user_ids)
      ? record.user_ids.filter((id): id is string => typeof id === "string" && id.length > 0)
      : [];
    const count = typeof record.count === "number" ? record.count : userIds.length;
    parsed.push({ emoji, count, user_ids: userIds });
  }
  return parsed;
}

/** Hears every change of a Space's shared workspaces, and once more after the connection was away. */
export function useSharedChanges(
  spaceId: string | undefined,
  onChange: (change: SharedChange) => void,
) {
  const latest = useRef(onChange);
  useEffect(() => {
    latest.current = onChange;
  });
  useEffect(() => {
    if (!spaceId) return;
    const hear = (raw: Event) => {
      const event = (raw as CustomEvent<SpaceEvent>).detail;
      if (event?.space_id !== spaceId) return;
      if (event.type && event.type !== sharedWorkspaceTopic) return;
      latest.current({
        workspaceId: text(event.payload.workspace_id),
        chatId: text(event.payload.chat_id),
        turnId: text(event.payload.turn_id),
      });
    };
    const everything = () => latest.current({});
    window.addEventListener(spaceSharedWorkspaceEvent, hear);
    window.addEventListener(spacesResyncEvent, everything);
    const stop = onRealtimeOpen(everything);
    return () => {
      window.removeEventListener(spaceSharedWorkspaceEvent, hear);
      window.removeEventListener(spacesResyncEvent, everything);
      stop();
    };
  }, [spaceId]);
}

/** Hears live reaction and ephemeral typing events for a Space's shared workspaces. */
export function useSharedCollabEvents(
  spaceId: string | undefined,
  handlers: {
    onReaction?(event: SharedReactionEvent): void;
    onTyping?(event: SharedTypingEvent): void;
  },
) {
  const latest = useRef(handlers);
  useEffect(() => {
    latest.current = handlers;
  });
  useEffect(() => {
    if (!spaceId) return;
    const hear = (raw: Event) => {
      const event = (raw as CustomEvent<SpaceEvent>).detail;
      if (event?.space_id !== spaceId) return;
      if (event.type === sharedWorkspaceReactionTopic) {
        const workspaceId = text(event.payload.workspace_id) ?? event.entity_id ?? "";
        const turnId = text(event.payload.turn_id);
        if (!workspaceId || !turnId) return;
        latest.current.onReaction?.({
          workspaceId,
          chatId: text(event.payload.chat_id) ?? "",
          turnId,
          userId: text(event.payload.user_id) ?? event.actor_user_id ?? "",
          emoji: text(event.payload.emoji) ?? "",
          added: event.payload.added !== false,
          reactions: parseReactions(event.payload.reactions),
        });
        return;
      }
      if (event.type === sharedWorkspaceTypingTopic) {
        const workspaceId = text(event.payload.workspace_id) ?? event.entity_id ?? "";
        const userId = text(event.payload.user_id) ?? event.actor_user_id ?? "";
        if (!workspaceId || !userId) return;
        latest.current.onTyping?.({
          workspaceId,
          chatId: text(event.payload.chat_id) ?? "",
          userId,
          active: event.payload.active === true,
        });
      }
    };
    window.addEventListener(spaceSharedWorkspaceEvent, hear);
    return () => window.removeEventListener(spaceSharedWorkspaceEvent, hear);
  }, [spaceId]);
}
