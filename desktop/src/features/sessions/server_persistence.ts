import { apiRequest } from "@/api/client/request";
import type { BotsPersistence, SessionsPersistence } from "./persistence_port";
import { listConversations, saveConversation } from "@misty/work/conversation/conversations_api";
import { serverSession } from "./conversations/server_conversations";

interface ServerOwnerBot {
  id: string;
  owner_user_id?: string;
  home_device_id: string;
  name: string;
  avatar?: string;
  thread_id: string;
  revision?: number;
  archived_at?: string | null;
  created_at?: string;
  updated_at?: string;
}

function toTimestamp(iso?: string): number {
  if (!iso) return Date.now();
  const parsed = Date.parse(iso);
  return Number.isFinite(parsed) ? parsed : Date.now();
}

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
  async list(account) {
    if (!account) return [];
    const res = await apiRequest<{ bots?: ServerOwnerBot[] }>("/me/bots");
    const items = Array.isArray(res?.bots) ? res.bots : [];
    return items
      .filter((row) => !row.archived_at)
      .map((row) => ({
        botId: row.id,
        account: row.owner_user_id || account,
        name: row.name,
        avatar: row.avatar || null,
        deviceId: row.home_device_id,
        deviceName: row.home_device_id,
        locationOverride: null,
        provider: "claude",
        model: "",
        instructions: "",
        sessionId: row.thread_id || `sess_${row.id}`,
        archived: Boolean(row.archived_at),
        createdAt: toTimestamp(row.created_at),
        updatedAt: toTimestamp(row.updated_at),
      }));
  },
  async upsert(bot) {
    await apiRequest("/me/bots", {
      method: "PUT",
      body: JSON.stringify({
        id: bot.botId,
        home_device_id: bot.deviceId,
        name: bot.name,
        avatar: bot.avatar ?? "",
        thread_id: bot.sessionId,
        expected_revision: 0,
      }),
    }).catch(() => undefined);
    return bot;
  },
  async delete(_account, botId) {
    await apiRequest("/me/bots", {
      method: "PUT",
      body: JSON.stringify({
        id: botId,
        archived: true,
        expected_revision: 0,
      }),
    }).catch(() => undefined);
  },
};
