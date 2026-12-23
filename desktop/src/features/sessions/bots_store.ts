import { create } from "zustand";
import {
  botWorkspaceId,
  isDedicatedBotHost,
  parseBotWorkspaceId,
  type BotRecord,
} from "@misty/work/bots/bot_identity";
import { botsPersistencePort } from "./persistence_port";
import { useSessionRegistry, createLogicalSessionId } from "./session_registry";

export { botWorkspaceId, isDedicatedBotHost, parseBotWorkspaceId, type BotRecord };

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
  /** The names of the owner's computers, by device ID. */
  computers: Readonly<Record<string, string>>;
  hydrated: boolean;
  hydrate: (account: string) => Promise<void>;
  nameComputers: (computers: Readonly<Record<string, string>>) => void;
  upsertBot: (
    input: Omit<BotRecord, "botId" | "sessionId" | "archived" | "createdAt" | "updatedAt"> & {
      botId?: string;
      sessionId?: string;
    },
  ) => Promise<BotRecord>;
  /** The folder its computer says the Bot works in. */
  noteFolder: (botId: string, folder: string) => void;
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

const byId = (bots: readonly BotRecord[]) =>
  Object.fromEntries(bots.map((bot) => [bot.botId, bot]));

export const useBotsStore = create<BotsStoreState>((set, get) => {
  const named = (bot: BotRecord): BotRecord => ({
    ...bot,
    deviceName: get().computers[bot.deviceId] || bot.deviceName,
  });
  return {
    account: "",
    botsById: {},
    computers: {},
    hydrated: false,

    async hydrate(account) {
      if (get().account !== account) set({ account, botsById: {}, hydrated: false });
      const persistence = botsPersistencePort.maybe();
      if (!persistence || !account) {
        set({ hydrated: true });
        return;
      }
      const before = get().botsById;
      const rows = await persistence.list(account).catch(() => null);
      if (get().account !== account) return;
      if (!rows) {
        set({ hydrated: true });
        return;
      }
      const bots = rows.filter((row) => row?.botId && !row.archived).map(named);
      bots.forEach(syncBotIntoSessionRegistry);
      const botsById = byId(bots);
      for (const gone of Object.values(before))
        if (!botsById[gone.botId]) useSessionRegistry.getState().archiveSession(gone.sessionId);
      set({ botsById, hydrated: true });
    },

    nameComputers(computers) {
      set({ computers });
      const bots = Object.values(get().botsById);
      const next = bots.map(named);
      if (next.every((bot, at) => bot.deviceName === bots[at]!.deviceName)) return;
      next.forEach(syncBotIntoSessionRegistry);
      set({ botsById: byId(next) });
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
      const persisted = persistence ? await persistence.upsert(record, existing) : record;

      syncBotIntoSessionRegistry(persisted);
      set((state) => ({ botsById: { ...state.botsById, [persisted.botId]: persisted } }));
      return persisted;
    },

    noteFolder(botId, folder) {
      const bot = get().botsById[botId];
      const locationOverride = folder || null;
      if (!bot || (bot.locationOverride ?? null) === locationOverride) return;
      const next = { ...bot, locationOverride };
      set((state) => ({ botsById: { ...state.botsById, [botId]: next } }));
      void botsPersistencePort
        .maybe()
        ?.keep?.(next)
        .catch(() => undefined);
    },

    async deleteBot(botId) {
      const existing = get().botsById[botId];
      const persistence = botsPersistencePort.maybe();
      if (persistence && existing) await persistence.delete(existing);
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
  };
});
