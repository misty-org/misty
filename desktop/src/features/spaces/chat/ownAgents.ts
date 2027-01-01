import { useEffect, useMemo } from "react";
import { useAgentAccountId } from "@features/agents";
import { useBotsStore } from "@features/agents/sessions/botsStore";
import type { MentionableAgent } from "@misty/live/spaces/messageList";

/**
 * In Space chats (DMs, Group DMs, Channels), users can @mention ONLY their own
 * Bots (never workspace agents or workspaces). Bots stay private by default and
 * prepare draft replies for explicit reviewed publish back into the Space.
 */
export function useMentionableAgents(
  userId: string | undefined,
  _spaceId?: string,
): MentionableAgent[] {
  const accountId = useAgentAccountId();
  const botAccount = useBotsStore((state) => state.account);
  const botsHydrated = useBotsStore((state) => state.hydrated);
  const botsById = useBotsStore((state) => state.botsById);
  const scope = userId ? accountId || userId : "";

  useEffect(() => {
    if (scope && (!botsHydrated || botAccount !== scope)) {
      void useBotsStore.getState().hydrate(scope);
    }
  }, [scope, botsHydrated, botAccount]);

  return useMemo(() => {
    if (!userId) return [];
    const out: MentionableAgent[] = [];
    const seenIds = new Set<string>();
    const seenNames = new Set<string>();
    const bots = Object.values(botsById)
      .filter((bot) => !bot.archived)
      .sort((a, b) => b.updatedAt - a.updatedAt);
    for (const bot of bots) {
      const nameKey = bot.name.trim().toLocaleLowerCase();
      if (!nameKey || seenIds.has(bot.botId) || seenNames.has(nameKey)) continue;
      seenIds.add(bot.botId);
      seenNames.add(nameKey);
      out.push({
        agent_id: bot.botId,
        agent_name: bot.name,
        owner_user_id: userId,
        kind: "bot",
        detail: bot.deviceName ? `Bot on ${bot.deviceName}` : "Bot",
      });
    }
    return out;
  }, [botsById, userId]);
}
