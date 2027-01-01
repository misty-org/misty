import type { SpaceMessage } from "@features/spaces/api/dto/entities";
import { useBotsStore } from "@features/agents/sessions";
import type { MentionableAgent } from "@misty/live/spaces/messageList";

/**
 * Resolves `@mention` targets in a Space message strictly to the current user's own Bots
 * and own workspace agents. People can never trigger another person's Bot.
 */
export function mentionedAgents(
  spans: SpaceMessage["content"],
  agents: readonly MentionableAgent[],
  ownerUserId?: string,
): MentionableAgent[] {
  const ownedBots = useBotsStore.getState().botsById;
  const ids = [
    ...new Set(
      spans.flatMap((span) =>
        span.type === "mention" && "agent_id" in span && span.agent_id ? [span.agent_id] : [],
      ),
    ),
  ];

  return ids
    .flatMap((id) => {
      const agent = agents.find((item) => {
        if (item.agent_id !== id) return false;
        if (item.kind === "bot") {
          const owned = ownedBots[item.agent_id];
          if (!owned || owned.archived) return false;
          if (ownerUserId && owned.account && owned.account !== ownerUserId) return false;
          return true;
        }
        return !ownerUserId || !item.owner_user_id || item.owner_user_id === ownerUserId;
      });
      return agent ? [agent] : [];
    })
    .slice(0, 3);
}
