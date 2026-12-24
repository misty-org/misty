import { apiRequest } from "@/api/client/request";
import type { BotsPersistence, SessionsPersistence } from "./persistence_port";
import { listConversations, saveConversation } from "@misty/work/conversation/conversations_api";
import {
  deleteServerBot,
  listServerBots,
  recordOfServerBot,
  saveBot,
} from "@misty/work/bots/bots_api";
import { serverSession } from "./conversations/server_conversations";

export const mobileServerSessionsPersistence: SessionsPersistence = {
  async list(account) {
    if (!account) return [];
    const rows = await listConversations(apiRequest);
    return rows.map((row) => serverSession(account, row));
  },
  async upsert(_account, session) {
    await saveConversation(
      apiRequest,
      session.sessionId,
      {
        workspace_id: session.workspaceId,
        device_id: session.activeDeviceId,
        engine_id: session.provider || "claude",
        title: session.agentName || session.workspaceName,
        status: session.status,
      },
      0,
    ).catch(() => undefined);
  },
  async updateStatus() {
    // Status updates are observed via server/host event cursors on mobile.
  },
  async switchDevice() {
    // Execution host switches are verified on the target host.
  },
};

export const mobileServerBotsPersistence: BotsPersistence = {
  async listWithSigned(account) {
    if (!account) return [];
    const rows = await listServerBots(apiRequest);
    return rows
      .filter((row) => !row.archived_at)
      .map((row) => ({ record: recordOfServerBot(row, account), signed: row }));
  },
  async list(account) {
    if (!account) return [];
    const bots = (await listServerBots(apiRequest)).map((row) => recordOfServerBot(row, account));
    return bots.filter((bot) => !bot.archived);
  },
  async upsert(bot, before, signed) {
    const serverRow = await saveBot(apiRequest, bot, before, signed);
    return { record: bot, signed: serverRow };
  },
  delete: (bot) => deleteServerBot(apiRequest, bot),
};
