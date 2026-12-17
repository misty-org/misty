import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import type { MentionableAgent } from "./use_space_message_spans_store";
export function mentionedAgents(
  spans: SpaceMessage["content"],
  agents: readonly MentionableAgent[],
  ownerUserId?: string,
): MentionableAgent[] {
  const ids = [
    ...new Set(
      spans.flatMap((span) =>
        span.type === "mention" && "agent_id" in span && span.agent_id ? [span.agent_id] : [],
      ),
    ),
  ];
  return ids
    .flatMap((id) => {
      const agent = agents.find(
        (item) =>
          item.agent_id === id && (!ownerUserId || item.owner_user_id === ownerUserId),
      );
      return agent ? [agent] : [];
    })
    .slice(0, 3);
}
