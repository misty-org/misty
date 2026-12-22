import { createPort } from "@/shared/lib/seams";
import type { BotRecord } from "./bot_identity";
import type { AgentSession, RuntimeBinding, UnifiedSessionStatus } from "./types";

export interface SessionsPersistence {
  list(account: string): Promise<AgentSession[]>;
  upsert(account: string, commandId: string, session: AgentSession): Promise<void>;
  bindRuntime(account: string, commandId: string, binding: RuntimeBinding): Promise<void>;
  updateStatus(
    account: string,
    commandId: string,
    sessionId: string,
    status: UnifiedSessionStatus,
    statusDetail: string,
  ): Promise<void>;
  switchDevice(
    account: string,
    commandId: string,
    sessionId: string,
    targetDeviceId: string,
    expectedEpoch: number,
  ): Promise<void>;
  archive(account: string, commandId: string, sessionId: string): Promise<void>;
}

export interface BotsPersistence {
  list(account: string): Promise<BotRecord[]>;
  upsert(bot: BotRecord): Promise<BotRecord>;
  delete(account: string, botId: string): Promise<void>;
}

export const sessionsPersistencePort = createPort<SessionsPersistence>("sessionsPersistence");
export const botsPersistencePort = createPort<BotsPersistence>("botsPersistence");
