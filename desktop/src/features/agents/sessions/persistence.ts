import { invoke } from "@tauri-apps/api/core";
import type { BotRecord } from "@misty/agent-kit/bots/botIdentity";
import {
  deleteServerBot,
  listServerBots,
  recordOfServerBot,
  saveServerBot,
} from "@misty/agent-kit/bots/botsApi";
import { apiRequest } from "@api/client/request";
import { hasTauriInternals } from "@shared/platform/tauri";
import type { SignedBotRecord } from "@misty/agent-kit/bots/botCardTypes";
import type { AgentSession, UnifiedSessionStatus } from "./types";

/** Keeps the person's chats on this computer. */
export const sessionsPersistence = {
  async list(account: string): Promise<AgentSession[]> {
    if (!hasTauriInternals() || !account) return [];
    return invoke<AgentSession[]>("sessions_list", { account });
  },
  async upsert(account: string, session: AgentSession) {
    if (!hasTauriInternals() || !account) return;
    await invoke("sessions_upsert", { account, session });
  },
  async updateStatus(
    account: string,
    sessionId: string,
    status: UnifiedSessionStatus,
    statusDetail: string,
  ) {
    if (!hasTauriInternals() || !account) return;
    await invoke("sessions_update_status", { account, sessionId, status, statusDetail });
  },
  async switchDevice(
    account: string,
    sessionId: string,
    targetDeviceId: string,
    expectedEpoch: number,
  ) {
    if (!hasTauriInternals() || !account) return;
    await invoke("sessions_switch_device", {
      account,
      sessionId,
      targetDeviceId,
      expectedEpoch,
    });
  },
};

const keepBot = (bot: BotRecord) => invoke<BotRecord>("bots_upsert", { bot });
const dropBot = ({ account, botId }: BotRecord) => invoke("bots_delete", { account, botId });

/** Bots are kept on the server. This computer's copy shows them while it can't be reached, and holds their folders. */
export const botsPersistence = {
  async list(account: string): Promise<{ record: BotRecord; signed?: SignedBotRecord }[]> {
    if (!hasTauriInternals() || !account) return [];
    const kept = await invoke<BotRecord[]>("bots_list", { account });
    if (account === "local") return kept.map((record) => ({ record }));
    const rows = await listServerBots(apiRequest).catch(() => null);
    if (!rows) return kept.map((record) => ({ record }));
    const known = new Map(kept.map((bot) => [bot.botId, bot]));
    const saved = new Set(rows.map((row) => row.id));
    const unsent = kept.filter((bot) => !bot.archived && !saved.has(bot.botId));
    for (const bot of unsent) await saveServerBot(apiRequest, bot).catch(() => undefined);
    const entries = rows.map((row) => ({
      record: recordOfServerBot(row, account, known.get(row.id)),
      signed: row,
    }));
    // Keep archived Bots in local persistence and store so Archived view and Restore survive restarts.
    await Promise.allSettled(entries.map(({ record }) => keepBot(record)));
    return [...entries, ...unsent.map((record) => ({ record }))];
  },
  async delete(bot: BotRecord) {
    if (!hasTauriInternals()) return;
    if (bot.account !== "local") await deleteServerBot(apiRequest, bot);
    await dropBot(bot);
  },
};
