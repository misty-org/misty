import { createPort } from "@/shared/lib/seams";
import type { BotRecord } from "./bot_identity";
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
  upsert(bot: BotRecord): Promise<BotRecord>;
  delete(account: string, botId: string): Promise<void>;
}

export const sessionsPersistencePort = createPort<SessionsPersistence>("sessionsPersistence");
export const botsPersistencePort = createPort<BotsPersistence>("botsPersistence");
