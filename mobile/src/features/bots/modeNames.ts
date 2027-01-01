import type { BotPermissionMode } from "@misty/agent-kit/bots/botCardTypes";

/** What a Bot does before it acts, from the least it may do to the most. */
export const modeNames: Record<BotPermissionMode, string> = {
  ask: "Ask first",
  approved_ahead: "Approved only",
  bypass: "Don’t ask",
};
