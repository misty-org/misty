import { invoke } from "@tauri-apps/api/core";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type { BotsPersistence, SessionsPersistence } from "./persistence_port";
import type { BotRecord } from "./bot_identity";
import type { AgentSession } from "./types";

export const desktopSessionsPersistence: SessionsPersistence = {
  async list(account) {
    if (!hasTauriInternals() || !account) return [];
    return invoke<AgentSession[]>("sessions_list", { account });
  },
  async upsert(account, commandId, session) {
    if (!hasTauriInternals() || !account) return;
    await invoke("sessions_upsert", { account, commandId, session });
  },
  async bindRuntime(account, commandId, binding) {
    if (!hasTauriInternals() || !account) return;
    await invoke("sessions_bind_runtime", { account, commandId, binding });
  },
  async updateStatus(account, commandId, sessionId, status, statusDetail) {
    if (!hasTauriInternals() || !account) return;
    await invoke("sessions_update_status", { account, commandId, sessionId, status, statusDetail });
  },
  async switchDevice(account, commandId, sessionId, targetDeviceId, expectedEpoch) {
    if (!hasTauriInternals() || !account) return;
    await invoke("sessions_switch_device", {
      account,
      commandId,
      sessionId,
      targetDeviceId,
      expectedEpoch,
    });
  },
  async archive(account, commandId, sessionId) {
    if (!hasTauriInternals() || !account) return;
    await invoke("sessions_archive", { account, commandId, sessionId });
  },
};

export const desktopBotsPersistence: BotsPersistence = {
  async list(account) {
    if (!hasTauriInternals() || !account) return [];
    return invoke<BotRecord[]>("bots_list", { account });
  },
  async upsert(bot) {
    if (!hasTauriInternals()) return bot;
    return invoke<BotRecord>("bots_upsert", { bot });
  },
  async delete(account, botId) {
    if (!hasTauriInternals() || !account) return;
    await invoke("bots_delete", { account, botId });
  },
};
