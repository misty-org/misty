import { invoke } from "@tauri-apps/api/core";
import type { BotRecord } from "@misty/work/bots/bot_identity";
import {
  deleteServerBot,
  listServerBots,
  recordOfServerBot,
  saveBot,
  saveServerBot,
} from "@misty/work/bots/bots_api";
import { apiRequest } from "@/api/client/request";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type { BotsPersistence, SessionsPersistence } from "./persistence_port";
import type { AgentSession } from "./types";

export const desktopSessionsPersistence: SessionsPersistence = {
  async list(account) {
    if (!hasTauriInternals() || !account) return [];
    return invoke<AgentSession[]>("sessions_list", { account });
  },
  async upsert(account, session) {
    if (!hasTauriInternals() || !account) return;
    await invoke("sessions_upsert", { account, session });
  },
  async updateStatus(account, sessionId, status, statusDetail) {
    if (!hasTauriInternals() || !account) return;
    await invoke("sessions_update_status", { account, sessionId, status, statusDetail });
  },
  async switchDevice(account, sessionId, targetDeviceId, expectedEpoch) {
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
export const desktopBotsPersistence: BotsPersistence = {
  async listWithSigned(account) {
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
    // A Bot this computer can't keep a copy of is still shown while the server is there.
    await Promise.allSettled(
      entries.map(({ record }) =>
        record.archived ? known.has(record.botId) && dropBot(record) : keepBot(record),
      ),
    );
    return [...entries, ...unsent.map((record) => ({ record }))].filter(
      ({ record }) => !record.archived,
    );
  },
  async list(account) {
    const entries = await this.listWithSigned!(account);
    return entries.map((entry) => entry.record);
  },
  async upsert(bot, before, signed) {
    if (!hasTauriInternals()) return bot;
    let serverRow;
    if (bot.account !== "local") serverRow = await saveBot(apiRequest, bot, before, signed);
    const kept = await keepBot(bot);
    return serverRow ? { record: kept, signed: serverRow } : kept;
  },
  async keep(bot) {
    if (hasTauriInternals()) await keepBot(bot);
  },
  async delete(bot) {
    if (!hasTauriInternals()) return;
    if (bot.account !== "local") await deleteServerBot(apiRequest, bot);
    await dropBot(bot);
  },
};
