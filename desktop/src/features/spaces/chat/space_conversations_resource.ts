import { readAPIAccountId } from "@/api/client/session";
import { create } from "zustand";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceChannelCategory, SpaceConversation } from "@/features/spaces/api/dto/entities";
import {
  peekSpaceResource,
  refreshSpaceResource,
  setSpaceResource,
  useSpaceResource,
  useSpaceResources,
} from "@/features/spaces/api/space_resource";
import { coalescedReload, coalescedReloadPending } from "@misty/work/realtime/coalesced_reload";

const path = (spaceId: string) => `/spaces/${encodeURIComponent(spaceId)}/conversations`;
const categoriesPath = (spaceId: string) => `/spaces/${encodeURIComponent(spaceId)}/categories`;

const useEveryoneUnread = create<{ counts: Record<string, number> }>(() => ({ counts: {} }));
const everyoneKey = (spaceId: string) => `${readAPIAccountId()}:${spaceId}`;
const setEveryoneUnread = (spaceId: string, count: number) =>
  useEveryoneUnread.setState((state) =>
    state.counts[everyoneKey(spaceId)] === count
      ? state
      : { counts: { ...state.counts, [everyoneKey(spaceId)]: count } },
  );

const load = (spaceId: string) =>
  spacesAPI.conversations(spaceId).then((result) => {
    setEveryoneUnread(spaceId, result.everyone_unread_count ?? 0);
    setSpaceResource<SpaceChannelCategory[]>(categoriesPath(spaceId), result.categories ?? []);
    return result.conversations;
  });

const joinLoad = (spaceId: string) =>
  refreshSpaceResource(path(spaceId), () => load(spaceId), { join: true }).then(
    () => peekSpaceResource<SpaceChannelCategory[]>(categoriesPath(spaceId)) ?? [],
  );

export function useSpaceChannelCategoryList(spaceId: string) {
  return useSpaceResource<SpaceChannelCategory[]>(spaceId ? categoriesPath(spaceId) : null, () =>
    joinLoad(spaceId),
  );
}

export function updateSpaceChannelCategories(
  spaceId: string,
  update: (current: SpaceChannelCategory[]) => SpaceChannelCategory[],
) {
  setSpaceResource<SpaceChannelCategory[]>(categoriesPath(spaceId), (current) =>
    update(current ?? []),
  );
}

export function useSpaceEveryoneUnread(spaceId: string): number {
  return useEveryoneUnread((state) => state.counts[everyoneKey(spaceId)] ?? 0);
}

/** The conversations of several Spaces, with what is unread for everyone in each. */
export function useSpacesConversations(spaceIds: readonly string[]) {
  const { entries } = useSpaceResources(spaceIds.map(path), (at) => load(spaceIds[at]!));
  const everyone = useEveryoneUnread((state) => state.counts);
  return spaceIds.map((spaceId, at) => ({
    spaceId,
    conversations: entries[at]?.data ?? [],
    everyoneUnread: everyone[everyoneKey(spaceId)] ?? 0,
  }));
}

const reloadKey = (spaceId: string) => `conversations:${spaceId}`;

export function reloadSpaceConversationsForMessage(spaceId: string) {
  return coalescedReload(reloadKey(spaceId), () => reloadSpaceConversations(spaceId));
}

export function markSpaceChatReadLocally(spaceId: string, conversationId: string) {
  if (!conversationId) return setEveryoneUnread(spaceId, 0);
  updateSpaceConversations(spaceId, (current) =>
    current.some((item) => item.id === conversationId && item.unread_count)
      ? current.map((item) => (item.id === conversationId ? { ...item, unread_count: 0 } : item))
      : current,
  );
}

const readReloadDelayMs = 1_000;
const readReloadTimers = new Map<string, ReturnType<typeof setTimeout>>();

export function applySpaceChatReadMarker(
  spaceId: string,
  conversationId: string,
  caughtUp: boolean,
) {
  if (caughtUp) return markSpaceChatReadLocally(spaceId, conversationId);
  if (readReloadTimers.has(spaceId)) return;
  readReloadTimers.set(
    spaceId,
    setTimeout(() => {
      readReloadTimers.delete(spaceId);
      void reloadSpaceConversationsForMessage(spaceId).catch(() => undefined);
    }, readReloadDelayMs),
  );
}

export function spaceChatReadSaved(spaceId: string, conversationId: string) {
  markSpaceChatReadLocally(spaceId, conversationId);
  if (coalescedReloadPending(reloadKey(spaceId)))
    void reloadSpaceConversationsForMessage(spaceId).catch(() => {});
}

export function useSpaceConversationList(spaceId: string) {
  return useSpaceResource<SpaceConversation[]>(spaceId ? path(spaceId) : null, () => load(spaceId));
}

export function reloadSpaceConversations(spaceId: string) {
  return refreshSpaceResource(path(spaceId), () => load(spaceId));
}

export function peekSpaceConversation(spaceId: string, conversationId: string) {
  return peekSpaceResource<SpaceConversation[]>(path(spaceId))?.find(
    (item) => item.id === conversationId,
  );
}

export function updateSpaceConversations(
  spaceId: string,
  update: (current: SpaceConversation[]) => SpaceConversation[],
) {
  const current = peekSpaceResource<SpaceConversation[]>(path(spaceId));
  if (current) setSpaceResource<SpaceConversation[]>(path(spaceId), update(current));
}
