import { createSpaceSearch, type SpaceTextHit } from "@misty/work/search/space_search";
import { spaceRequest } from "@/features/spaces/api/api";
import { spaceChatConversationPath, spaceChatPath } from "@/features/spaces/chat/chat_route";

export interface SpaceSearchHit extends Omit<SpaceTextHit, "spaceId"> {
  href: string;
}

const search = createSpaceSearch(spaceRequest);

const hrefOf = ({ kind, id, spaceId, conversationId }: SpaceTextHit) =>
  kind === "task"
    ? `/spaces/${encodeURIComponent(spaceId)}/tasks?${new URLSearchParams({ task: id })}`
    : conversationId
      ? spaceChatConversationPath(spaceId, conversationId)
      : spaceChatPath(spaceId);

export async function searchSpaceText(
  spaceId: string,
  query: string,
  signal?: AbortSignal,
  options: { tasks?: boolean; limit?: number } = {},
): Promise<SpaceSearchHit[]> {
  const hits = await search(spaceId, query, { ...options, signal });
  return hits.map((hit) => ({ ...hit, href: hrefOf(hit) }));
}
