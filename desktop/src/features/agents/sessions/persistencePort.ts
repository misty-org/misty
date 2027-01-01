import { createPort } from "@shared/lib/seams";
import type { SignedBotRecord } from "@misty/agent-kit/bots/botCardTypes";
import type { BotRecord } from "@misty/agent-kit/bots/botIdentity";
import type { AgentSession, UnifiedSessionStatus } from "./types";

export interface SessionsPersistence {
  list(account: string): Promise<AgentSession[]>;
  upsert(account: string, session: AgentSession): Promise<void>;
  updateStatus(
    account: string,
    sessionId: string,
    status: UnifiedSessionStatus,
    statusDetail: string,
  ): Promise<void>;
  switchDevice(
    account: string,
    sessionId: string,
    targetDeviceId: string,
    expectedEpoch: number,
  ): Promise<void>;
}

export interface PersistedBotEntry {
  record: BotRecord;
  signed?: SignedBotRecord;
}

export interface BotsPersistence {
  list(account: string): Promise<BotRecord[]>;
  listWithSigned?(account: string): Promise<PersistedBotEntry[]>;
  delete(bot: BotRecord): Promise<void>;
}

export const sessionsPersistencePort = createPort<SessionsPersistence>("sessionsPersistence");
export const botsPersistencePort = createPort<BotsPersistence>("botsPersistence");
