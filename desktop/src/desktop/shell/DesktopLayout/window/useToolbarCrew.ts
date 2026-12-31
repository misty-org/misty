import { useMemo } from "react";
import type { ToolbarWalker } from "@misty-ui/desktop";
import { botSummary } from "@misty/work/bots/botConversations";
import { useBotsStore } from "@/features/sessions";
import { useBotChats } from "@/desktop/shell/DesktopLayout/bots/botChats";

const words = { idle: "nothing to do", working: "working", needs_you: "waiting for you" } as const;

/** The person's Bots for the title bar, and what each is doing. */
export function useToolbarCrew(): ToolbarWalker[] {
  const botsById = useBotsStore((state) => state.botsById);
  const chats = useBotChats((state) => state.chats);

  return useMemo(
    () =>
      Object.values(botsById)
        .filter((bot) => !bot.archived)
        .map((bot) => {
          const summary = botSummary(chats, bot.botId).state;
          const state =
            summary === "waiting" ? "needs_you" : summary === "working" ? "working" : "idle";
          return {
            id: bot.avatar ? `bot:${bot.botId}:${bot.avatar}` : `bot:${bot.botId}`,
            label: `${bot.name}: ${words[state]}`,
            state,
          };
        }),
    [botsById, chats],
  );
}
