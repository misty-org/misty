import type { BotThreadState } from "@misty/work/bots/bot_runs";
import type { BotDelegationRecord, BotScheduleRecord } from "@misty/work/bots/bot_records";

const STORAGE_KEY = "misty.bot-controller.v1";

export interface PersistedBotControllerSnapshot {
  threadsByBotId: Record<string, BotThreadState>;
  delegationsById: Record<string, BotDelegationRecord>;
  schedulesById: Record<string, BotScheduleRecord>;
}

// Local cache only for client thread UI recovery when offline; authoritative
// schedule, delegation, and approval state lives on dedicated Bot host C.
export function readPersistedSnapshot(): PersistedBotControllerSnapshot {
  try {
    if (typeof localStorage === "undefined") {
      return { threadsByBotId: {}, delegationsById: {}, schedulesById: {} };
    }
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return { threadsByBotId: {}, delegationsById: {}, schedulesById: {} };
    const parsed = JSON.parse(raw) as Partial<PersistedBotControllerSnapshot>;
    return {
      threadsByBotId:
        parsed.threadsByBotId && typeof parsed.threadsByBotId === "object"
          ? parsed.threadsByBotId
          : {},
      delegationsById:
        parsed.delegationsById && typeof parsed.delegationsById === "object"
          ? parsed.delegationsById
          : {},
      schedulesById:
        parsed.schedulesById && typeof parsed.schedulesById === "object"
          ? parsed.schedulesById
          : {},
    };
  } catch {
    return { threadsByBotId: {}, delegationsById: {}, schedulesById: {} };
  }
}

export function writePersistedSnapshot(snapshot: PersistedBotControllerSnapshot): void {
  try {
    if (typeof localStorage === "undefined") return;
    localStorage.setItem(STORAGE_KEY, JSON.stringify(snapshot));
  } catch {
    // Ignore storage quota / private mode failures.
  }
}
