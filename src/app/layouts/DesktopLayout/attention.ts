import { useEffect, useMemo } from "react";
import { useAuth } from "@/features/account";
import { create } from "zustand";
import { useThreadStore } from "@/features/agents";
import { useSpaceWindowStore } from "@/features/app-windows";
import { useSpacesStore } from "@/features/spaces";
import { invoke } from "@/native/invoke";
import { useMessageNotices } from "@/shared/lib/message_notices";
import { hasTauriInternals } from "@/shared/platform/tauri";

export type AgentAttention = { count: number; waiting: boolean };

export type PlaceMark = {
  count: number;
  state?: "waiting" | "results";
};

function placeState(attention: AgentAttention | undefined): PlaceMark["state"] {
  if (!attention?.count) return undefined;
  return attention.waiting ? "waiting" : "results";
}

export const useSpaceMentions = create<{ bySpace: Record<string, number> }>(() => ({
  bySpace: {},
}));

export function useSpaceMentionCounting(): void {
  const { user } = useAuth();
  const current = useSpaceWindowStore((state) => state.identity.spaceId);
  useEffect(() => {
    if (!current) return;
    useSpaceMentions.setState((state) => {
      if (!state.bySpace[current]) return state;
      const bySpace = { ...state.bySpace };
      delete bySpace[current];
      return { bySpace };
    });
  }, [current]);
  useEffect(() => {
    const myId = user?.id;
    if (!myId) return;
    const onMessage = (raw: Event) => {
      const detail = (
        raw as CustomEvent<{
          spaceId?: string;
          event?: { type?: string; payload?: Record<string, unknown> };
        }>
      ).detail;
      const spaceId = detail?.spaceId;
      if (!spaceId || detail?.event?.type !== "message.created") return;
      if (useSpaceWindowStore.getState().identity.spaceId === spaceId) return;
      const payload = detail.event.payload ?? {};
      if (payload.sender_user_id === myId) return;
      const space = useSpacesStore.getState().spaces.find((item) => item.id === spaceId);
      if (!space) return;
      const content = Array.isArray(payload.content)
        ? (payload.content as { user_id?: unknown }[])
        : [];
      if (content.some((span) => span.user_id === myId))
        useSpaceMentions.setState((state) => ({
          bySpace: { ...state.bySpace, [spaceId]: (state.bySpace[spaceId] ?? 0) + 1 },
        }));
    };
    window.addEventListener("misty:space-message-event", onMessage);
    return () => window.removeEventListener("misty:space-message-event", onMessage);
  }, [user?.id]);
}

function useAgentAttentionBySpace(): Map<string, AgentAttention> {
  const channels = useThreadStore((state) => state.channels);
  return useMemo(() => {
    const bySpace = new Map<string, AgentAttention>();
    for (const channel of Object.values(channels)) {
      const unread = channel.threads.filter((thread) => thread.last_seq > thread.read_seq).length;
      if (!unread) continue;
      const held = bySpace.get(channel.place.spaceId) ?? { count: 0, waiting: false };
      held.count += unread;
      bySpace.set(channel.place.spaceId, held);
    }
    return bySpace;
  }, [channels]);
}

export function useAttentionCounts(): {
  bySpace: Map<string, PlaceMark>;
  total: number;
} {
  const invitations = useSpacesStore((state) => state.invitations.length);
  const mentions = useSpaceMentions((state) => state.bySpace);
  const agents = useAgentAttentionBySpace();
  const bySpace = new Map<string, PlaceMark>();
  const ids = new Set([...agents.keys(), ...Object.keys(mentions)]);
  let agentThreads = 0;
  let mentionTotal = 0;
  for (const id of ids) {
    const attention = agents.get(id);
    agentThreads += attention?.count ?? 0;
    mentionTotal += mentions[id] ?? 0;
    bySpace.set(id, { count: mentions[id] ?? 0, state: placeState(attention) });
  }
  return {
    bySpace,
    total: agentThreads + mentionTotal + invitations,
  };
}

export function useAppBadge(): void {
  const counts = useAttentionCounts();
  const shown = useMessageNotices((state) => state.value.badge);
  const total = shown ? counts.total : 0;
  useEffect(() => {
    if (!hasTauriInternals()) return;
    void invoke("app_set_badge", { count: total }).catch(() => undefined);
  }, [total]);
}

export function AppBadgeSync(): null {
  useAppBadge();
  return null;
}
