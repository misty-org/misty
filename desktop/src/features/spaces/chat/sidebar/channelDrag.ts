import { notify } from "@misty-ui/desktop";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceChannelCategory, SpaceConversation } from "@/features/spaces/api/dto/entities";
import { isPrivateAudience } from "@misty/work/spaces/channelAudience";
import {
  peekSpaceConversation,
  reloadSpaceConversations,
  updateSpaceChannelCategories,
  updateSpaceConversations,
} from "@/features/spaces/chat/spaceConversationsResource";

export const channelDragScope = (spaceId: string) => `space-channels:${spaceId}`;
export const categoryDragScope = (spaceId: string) => `space-categories:${spaceId}`;

function placeIn(
  ids: string[],
  moving: string,
  targetId: string,
  after: boolean,
  elsewhere: "start" | "end" | null = null,
) {
  const rest = ids.filter((id) => id !== moving);
  const at = rest.indexOf(targetId);
  const outside = elsewhere ?? (after ? "end" : "start");
  const index = at < 0 ? (outside === "end" ? rest.length : 0) : at + (after ? 1 : 0);
  const order = [...rest.slice(0, index), moving, ...rest.slice(index)];
  const unchanged = ids.length === order.length && order.every((id, i) => id === ids[i]);
  return { order, afterId: index > 0 ? rest[index - 1]! : null, unchanged };
}

const settle = (spaceId: string, failure: string) => (request: Promise<unknown>) =>
  void request
    .catch(() => notify({ message: failure, tone: "error" }))
    .finally(() => void reloadSpaceConversations(spaceId).catch(() => undefined));

export function canDragChannel(channel: SpaceConversation | undefined, manage: boolean) {
  return manage || Boolean(channel && isPrivateAudience(channel));
}

export function canDropChannel(spaceId: string, moving: string, manage: boolean) {
  return canDragChannel(peekSpaceConversation(spaceId, moving), manage);
}

export function dropChannel(
  spaceId: string,
  categoryId: string | null,
  channels: SpaceConversation[],
  moving: string,
  targetId: string,
  after: boolean,
) {
  const dragged =
    channels.find((channel) => channel.id === moving) ?? peekSpaceConversation(spaceId, moving);
  const own = dragged ? isPrivateAudience(dragged) : false;
  const peers = channels.filter(
    (channel) => channel.id === moving || isPrivateAudience(channel) === own,
  );
  const crossing = Boolean(targetId) && !peers.some((channel) => channel.id === targetId);
  const { order, afterId, unchanged } = placeIn(
    peers.map((channel) => channel.id),
    moving,
    targetId,
    after,
    crossing ? (own ? "start" : "end") : null,
  );
  if (unchanged) return;
  updateSpaceConversations(spaceId, (current) =>
    current.map((item) => {
      const position = order.indexOf(item.id);
      return position < 0 ? item : { ...item, category_id: categoryId, position };
    }),
  );
  settle(
    spaceId,
    "The channel couldn't be moved. Try again.",
  )(spacesAPI.placeConversation(spaceId, moving, categoryId, afterId));
}

export function dropCategory(
  spaceId: string,
  categories: SpaceChannelCategory[],
  moving: string,
  targetId: string,
  after: boolean,
) {
  const { order, afterId, unchanged } = placeIn(
    categories.map((category) => category.id),
    moving,
    targetId,
    after,
  );
  if (unchanged) return;
  updateSpaceChannelCategories(spaceId, (current) =>
    current.map((item) => {
      const position = order.indexOf(item.id);
      return position < 0 ? item : { ...item, position };
    }),
  );
  settle(
    spaceId,
    "The category couldn't be moved. Try again.",
  )(spacesAPI.updateCategory(spaceId, moving, { afterId }));
}

export function neighbour<T extends { id: string }>(items: T[], id: string, direction: -1 | 1) {
  const index = items.findIndex((item) => item.id === id);
  return index < 0 ? undefined : items[index + direction];
}
