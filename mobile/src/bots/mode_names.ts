import type { BotPermissionMode } from "@misty/work/bots/bot_card_types";

/** What a Bot does before it acts, from the least it may do to the most. */
export const modeNames: Record<BotPermissionMode, string> = {
  ask: "Ask first",
  approved_ahead: "Approved only",
  bypass: "Don’t ask",
};
