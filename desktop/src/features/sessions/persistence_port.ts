import { createPort } from "@/shared/lib/seams";
import type { BotRecord } from "@misty/work/bots/bot_identity";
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

export interface BotsPersistence {
  list(account: string): Promise<BotRecord[]>;
  upsert(bot: BotRecord, before?: BotRecord): Promise<BotRecord>;
  /** Saves what only this device keeps about a Bot. */
  keep?(bot: BotRecord): Promise<unknown>;
  delete(bot: BotRecord): Promise<void>;
}

export const sessionsPersistencePort = createPort<SessionsPersistence>("sessionsPersistence");
export const botsPersistencePort = createPort<BotsPersistence>("botsPersistence");
