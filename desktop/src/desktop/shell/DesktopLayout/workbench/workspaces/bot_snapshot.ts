import type { BotThreadState } from "@misty/work/bots/bot_runs";

const STORAGE_KEY = "misty.bot-controller.v2";

export interface PersistedBotControllerSnapshot {
  threadsByBotId: Record<string, BotThreadState>;
}

/** Local cache only for offline thread UI recovery; authoritative job/automation/approval state lives on the server. */
export function readPersistedSnapshot(): PersistedBotControllerSnapshot {
  try {
    if (typeof localStorage === "undefined") {
      return { threadsByBotId: {} };
    }
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return { threadsByBotId: {} };
    const parsed = JSON.parse(raw) as Partial<PersistedBotControllerSnapshot>;
    return {
      threadsByBotId:
        parsed.threadsByBotId && typeof parsed.threadsByBotId === "object"
          ? parsed.threadsByBotId
          : {},
    };
  } catch {
    return { threadsByBotId: {} };
  }
}

export function writePersistedSnapshot(snapshot: PersistedBotControllerSnapshot): void {
  try {
    if (typeof localStorage === "undefined") return;
    localStorage.setItem(STORAGE_KEY, JSON.stringify(snapshot));
  } catch {
    // Ignore storage quota or private mode failures.
  }
}
