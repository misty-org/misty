import type { SpaceChannelCategory, SpaceConversation } from "@/features/spaces/api/dto/entities";
import { isPrivateAudience } from "@/features/spaces/api/channel_audience";

export interface ChannelCategoryGroup {
  category: SpaceChannelCategory;
  channels: SpaceConversation[];
}

export interface ChannelLayout {
  loose: SpaceConversation[];
  categories: ChannelCategoryGroup[];
}

const byPosition = (
  left: { position?: number; created_at: string; id: string },
  right: { position?: number; created_at: string; id: string },
) =>
  (left.position ?? 0) - (right.position ?? 0) ||
  left.created_at.localeCompare(right.created_at) ||
  left.id.localeCompare(right.id);

const byPlace = (left: SpaceConversation, right: SpaceConversation) =>
  Number(isPrivateAudience(left)) - Number(isPrivateAudience(right)) || byPosition(left, right);

export function channelLayout(
  conversations: SpaceConversation[],
  categories: SpaceChannelCategory[],
): ChannelLayout {
  const known = new Set(categories.map((category) => category.id));
  const categoryId = (channel: SpaceConversation) =>
    channel.category_id && known.has(channel.category_id) ? channel.category_id : undefined;
  const channels = [...conversations].sort(byPlace);
  return {
    loose: channels.filter((channel) => !categoryId(channel)),
    categories: [...categories].sort(byPosition).map((category) => ({
      category,
      channels: channels.filter((channel) => categoryId(channel) === category.id),
    })),
  };
}

export function channelsIn(layout: ChannelLayout, categoryId: string | null | undefined) {
  if (!categoryId) return layout.loose;
  return layout.categories.find((group) => group.category.id === categoryId)?.channels ?? [];
}
