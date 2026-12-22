import { apiRequest } from "@/api/client/request";
import type { BotsPersistence, SessionsPersistence } from "./persistence_port";
import type { BotRecord } from "./bot_identity";
import { classifySessionStatus, type AgentSession } from "./types";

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

interface ServerOwnerAgentSession {
  id: string;
  owner_user_id?: string;
  workspace_id: string;
  device_id: string;
  engine_id: string;
  title?: string;
  status?: string;
  revision?: number;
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
    const res = await apiRequest<{ sessions?: ServerOwnerAgentSession[] }>("/me/agent-sessions");
    const items = Array.isArray(res?.sessions) ? res.sessions : [];
    return items.map((row) => ({
      sessionId: row.id,
      account: row.owner_user_id || account,
      workspaceId: row.workspace_id,
      workspaceName: row.title || row.workspace_id,
      checkoutId: "default",
      checkoutLabel: "default",
      activeDeviceId: row.device_id,
      activeDeviceName: row.device_id,
      ownerLeaseEpoch: row.revision ?? 1,
      agentName: row.title || row.engine_id || "Agent",
      provider: row.engine_id || "",
      model: "",
      status: classifySessionStatus(row.status),
      statusDetail: "",
      linkedTaskId: null,
      linkedSpaceId: null,
      linkedTaskKey: null,
      archived: false,
      createdAt: toTimestamp(row.created_at),
      lastActivityAt: toTimestamp(row.updated_at),
      bindings: [],
    }));
  },
  async upsert(_account, _commandId, session) {
    await apiRequest("/me/agent-sessions", {
      method: "PUT",
      body: JSON.stringify({
        id: session.sessionId,
        workspace_id: session.workspaceId,
        device_id: session.activeDeviceId,
        engine_id: session.provider || "claude",
        title: session.agentName || session.workspaceName,
        status: session.status,
        expected_revision: 0,
      }),
    }).catch(() => undefined);
  },
  async bindRuntime() {
    // Runtime bindings are owned by the execution host, not a phone.
  },
  async updateStatus() {
    // Status updates are observed via server/host event cursors on mobile.
  },
  async switchDevice() {
    // Execution host switches are verified on the target host.
  },
  async archive() {
    // Session archival is coordinated on desktop/host.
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
