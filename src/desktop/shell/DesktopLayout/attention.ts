import { useEffect } from "react";
import { useAuth } from "@/features/account";
import { create } from "zustand";
import { useSpaceWindowStore } from "@/features/app-windows";
import { useSpacesStore } from "@/features/spaces";
import { invoke } from "@/native/invoke";
import { useMessageNotices } from "@/shared/lib/message_notices";
import { hasTauriInternals } from "@/shared/platform/tauri";

export type PlaceMark = { count: number };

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

export function useAttentionCounts(): {
  bySpace: Map<string, PlaceMark>;
  total: number;
} {
  const invitations = useSpacesStore((state) => state.invitations.length);
  const mentions = useSpaceMentions((state) => state.bySpace);
  const bySpace = new Map<string, PlaceMark>();
  let total = invitations;
  for (const [id, count] of Object.entries(mentions)) {
    total += count;
    bySpace.set(id, { count });
  }
  return { bySpace, total };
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
