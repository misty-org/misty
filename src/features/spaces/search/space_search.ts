import { spaceRequest } from "@/features/spaces/api/api";
import type { SpaceMessage } from "@/features/spaces/api/dto/core";
import { spaceChatConversationPath, spaceChatPath } from "@/features/spaces/chat/chat_route";
import { spansToText } from "@/features/spaces/chat/components/message_text";

export interface SpaceSearchHit {
  kind: "message" | "task";
  id: string;
  title: string;
  text: string;
  href: string;
  updatedAt?: string;
}

const base = (spaceId: string) => `/spaces/${encodeURIComponent(spaceId)}`;

export async function searchSpaceMessages(
  spaceId: string,
  query: string,
  signal?: AbortSignal,
): Promise<SpaceMessage[]> {
  const words = query.trim();
  if (!spaceId || !words) return [];
  const found = await spaceRequest<{ messages: SpaceMessage[] }>(
    `${base(spaceId)}/messages/search?${new URLSearchParams({ q: words, limit: "25" })}`,
    { signal },
  );
  return found.messages ?? [];
}

export async function searchSpaceText(
  spaceId: string,
  query: string,
  signal?: AbortSignal,
  options: { tasks?: boolean; limit?: number } = {},
): Promise<SpaceSearchHit[]> {
  const words = query.trim();
  if (!spaceId || !words) return [];
  const [said, tasks] = await Promise.allSettled([
    spaceRequest<{ messages: SpaceMessage[] }>(
      `${base(spaceId)}/messages/search?${new URLSearchParams({
        q: words,
        limit: String(options.limit ?? 20),
      })}`,
      { signal },
    ),
    options.tasks === false
      ? Promise.resolve({ hits: [] })
      : spaceRequest<{
          hits: {
            task: { id: string; key: string; title: string };
            excerpt: string;
            where: string;
          }[];
        }>(`${base(spaceId)}/tasks/search?${new URLSearchParams({ q: words })}`, { signal }),
  ]);
  const hits: SpaceSearchHit[] = [];
  if (said.status === "fulfilled")
    for (const message of said.value.messages ?? [])
      hits.push({
        kind: "message",
        id: message.id,
        title: message.sender_name || "Message",
        text: spansToText(message.content),
        href: message.conversation_id
          ? spaceChatConversationPath(spaceId, message.conversation_id)
          : spaceChatPath(spaceId),
        updatedAt: message.created_at,
      });
  if (tasks.status === "fulfilled")
    for (const hit of tasks.value.hits ?? [])
      hits.push({
        kind: "task",
        id: hit.task.id,
        title: `${hit.task.key} ${hit.task.title}`,
        text: hit.excerpt,
        href: `${base(spaceId)}/tasks?${new URLSearchParams({ task: hit.task.id })}`,
      });
  signal?.throwIfAborted();
  return hits;
}
