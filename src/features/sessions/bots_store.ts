import { create } from "zustand";
import { botsPersistencePort } from "./persistence_port";
import { useSessionRegistry, createLogicalSessionId } from "./session_registry";

import { botWorkspaceId, isDedicatedBotHost, type BotRecord } from "./bot_identity";
export {
  botWorkspaceId,
  isDedicatedBotHost,
  parseBotWorkspaceId,
  type BotRecord,
} from "./bot_identity";

export function createBotId(): string {
  const rand =
    typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
      ? crypto.randomUUID().replace(/-/g, "").slice(0, 12)
      : `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 8)}`;
  return `bot_${rand}`;
}

interface BotsStoreState {
  account: string;
  botsById: Record<string, BotRecord>;
  hydrated: boolean;
  hydrate: (account: string) => Promise<void>;
  upsertBot: (
    input: Omit<BotRecord, "botId" | "sessionId" | "archived" | "createdAt" | "updatedAt"> & {
      botId?: string;
      sessionId?: string;
    },
  ) => Promise<BotRecord>;
  deleteBot: (botId: string) => Promise<void>;
  listBots: () => BotRecord[];
}

function syncBotIntoSessionRegistry(bot: BotRecord): void {
  const reg = useSessionRegistry.getState();
  const existing = reg.sessionsById[bot.sessionId];
  reg.upsertSession({
    sessionId: bot.sessionId,
    account: bot.account,
    workspaceId: botWorkspaceId(bot.botId),
    workspaceName: bot.name,
    checkoutId: "bot",
    checkoutLabel: bot.locationOverride || "Bot",
    activeDeviceId: bot.deviceId,
    activeDeviceName: bot.deviceName || (bot.deviceId === "local" ? "This computer" : bot.deviceId),
    agentName: bot.name,
    provider: bot.provider,
    model: bot.model,
    status: existing?.status ?? "idle",
    statusDetail: existing?.statusDetail ?? "",
    archived: bot.archived,
    createdAt: existing?.createdAt ?? bot.createdAt,
    lastActivityAt: existing?.lastActivityAt ?? bot.updatedAt,
  });
}

export const useBotsStore = create<BotsStoreState>((set, get) => ({
  account: "",
  botsById: {},
  hydrated: false,

  async hydrate(account) {
    set({ account });
    const persistence = botsPersistencePort.maybe();
    if (!persistence || !account) {
      set({ hydrated: true });
      return;
    }
    try {
      const rows = await persistence.list(account);
      const next: Record<string, BotRecord> = {};
      for (const row of rows) {
        if (!row?.botId || row.archived) continue;
        next[row.botId] = row;
        syncBotIntoSessionRegistry(row);
      }
      set({ botsById: next, hydrated: true });
    } catch {
      set({ hydrated: true });
    }
  },

  async upsertBot(input) {
    const now = Date.now();
    const existing = input.botId ? get().botsById[input.botId] : undefined;
    const trimmedDeviceId = input.deviceId.trim();
    if (!existing && !isDedicatedBotHost(trimmedDeviceId)) {
      throw new Error("Bots require an enrolled dedicated remote computer.");
    }
    const record: BotRecord = {
      botId: input.botId || createBotId(),
      account: input.account || get().account || "local",
      name: input.name.trim(),
      avatar: input.avatar ?? null,
      deviceId: trimmedDeviceId || existing?.deviceId || "local",
      deviceName:
        input.deviceName?.trim() ||
        (trimmedDeviceId === "local" ? "This computer" : trimmedDeviceId),
      locationOverride: input.locationOverride?.trim() || null,
      provider: input.provider.trim().toLowerCase() || "claude",
      model: input.model?.trim() || "",
      instructions: input.instructions?.trim() || "",
      sessionId: input.sessionId || existing?.sessionId || createLogicalSessionId(),
      archived: false,
      createdAt: existing?.createdAt ?? now,
      updatedAt: now,
    };

    const persistence = botsPersistencePort.maybe();
    const persisted = persistence ? await persistence.upsert(record) : record;

    syncBotIntoSessionRegistry(persisted);
    set((state) => ({
      botsById: {
        ...state.botsById,
        [persisted.botId]: persisted,
      },
    }));
    return persisted;
  },

  async deleteBot(botId) {
    const existing = get().botsById[botId];
    const account = existing?.account || get().account;
    const persistence = botsPersistencePort.maybe();
    if (persistence && account) {
      await persistence.delete(account, botId);
    }
    if (existing) {
      useSessionRegistry.getState().archiveSession(existing.sessionId);
    }
    set((state) => {
      const next = { ...state.botsById };
      delete next[botId];
      return { botsById: next };
    });
  },

  listBots() {
    return Object.values(get().botsById)
      .filter((bot) => !bot.archived)
      .sort((a, b) => b.updatedAt - a.updatedAt);
  },
}));
