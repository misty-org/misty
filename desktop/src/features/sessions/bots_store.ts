import { create } from "zustand";
import type {
  BotCardSpec,
  BotPermissionMode,
  SignedBotRecord,
} from "@misty/work/bots/bot_card_types";
import { botWorkspaceId, parseBotWorkspaceId, type BotRecord } from "@misty/work/bots/bot_identity";
import type { SignedBotCardPayload } from "@misty/work/bots/bots_api";
import { botsPersistencePort, type PersistedBotEntry } from "./persistence_port";
import { useSessionRegistry, createLogicalSessionId } from "./session_registry";

export { botWorkspaceId, parseBotWorkspaceId, type BotRecord };

export interface StoredBotRecord extends BotRecord {
  default_device_id: string | null;
  usual_space_id: string | null;
  permission_mode: BotPermissionMode;
  daily_minutes_limit: number;
  daily_usd_limit_cents: number;
  card_version: number;
  card: BotCardSpec;
  card_signature: string;
  signed_by_device_id: string;
  signed_at: string | null;
  requires_reconfirm: boolean;
  disabled_at: string | null;
  revision: number;
}

export type UpsertBotInput = Omit<
  BotRecord,
  "botId" | "sessionId" | "archived" | "createdAt" | "updatedAt" | "deviceId" | "deviceName"
> & {
  botId?: string;
  sessionId?: string;
  deviceId?: string | null;
  deviceName?: string;
  default_device_id?: string | null;
  usual_space_id?: string | null;
  permission_mode?: BotPermissionMode;
  daily_minutes_limit?: number;
  daily_usd_limit_cents?: number;
  card_version?: number;
  card?: BotCardSpec;
  card_signature?: string;
  signed_by_device_id?: string;
  signed_at?: string | null;
  requires_reconfirm?: boolean;
  disabled_at?: string | null;
  revision?: number;
};

export function createBotId(): string {
  const rand =
    typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
      ? crypto.randomUUID().replace(/-/g, "").slice(0, 12)
      : `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 8)}`;
  return `bot_${rand}`;
}

export function defaultBotCard(input: {
  job?: string;
  provider?: string;
  model?: string;
  usual_space_id?: string | null;
  default_device_id?: string | null;
  permission_mode?: BotPermissionMode;
  daily_minutes_limit?: number;
  daily_usd_limit_cents?: number;
}): BotCardSpec {
  const spaceId = input.usual_space_id ?? null;
  return {
    job: input.job?.trim() ?? "",
    provider: input.provider?.trim().toLowerCase() || "claude",
    model: input.model?.trim() ?? "",
    usual_space_id: spaceId,
    allowed_spaces: spaceId ? [spaceId] : [],
    allowed_projects: [],
    sites: [],
    open_web_enabled: false,
    command_line_enabled: false,
    allowed_network_hosts: [],
    approved_actions: [],
    permission_mode: input.permission_mode ?? "ask",
    daily_minutes_limit: input.daily_minutes_limit ?? 60,
    daily_usd_limit_cents: input.daily_usd_limit_cents ?? 0,
    default_device_id: input.default_device_id ?? null,
    automations_summary: [],
  };
}

export function toSignedBotRecord(bot: StoredBotRecord): SignedBotRecord {
  const createdIso = new Date(bot.createdAt || Date.now()).toISOString();
  const updatedIso = new Date(bot.updatedAt || Date.now()).toISOString();
  return {
    id: bot.botId,
    server_id: "",
    owner_user_id: bot.account,
    name: bot.name,
    avatar: bot.avatar ?? "",
    thread_id: bot.sessionId,
    provider: bot.provider,
    model: bot.model,
    instructions: bot.instructions,
    default_device_id: bot.default_device_id,
    usual_space_id: bot.usual_space_id,
    permission_mode: bot.permission_mode,
    daily_minutes_limit: bot.daily_minutes_limit,
    daily_usd_limit_cents: bot.daily_usd_limit_cents,
    card_version: bot.card_version,
    card: bot.card,
    card_signature: bot.card_signature,
    signed_by_device_id: bot.signed_by_device_id,
    signed_at: bot.signed_at,
    requires_reconfirm: bot.requires_reconfirm,
    disabled_at: bot.disabled_at,
    revision: bot.revision,
    archived_at: bot.archived ? updatedIso : null,
    created_at: createdIso,
    updated_at: updatedIso,
  };
}

function hydrateStoredBot(
  record: BotRecord,
  signed?: SignedBotRecord,
  previous?: StoredBotRecord,
): StoredBotRecord {
  const defaultDeviceId =
    signed?.default_device_id ?? record.deviceId ?? previous?.default_device_id ?? null;
  const usualSpaceId = signed?.usual_space_id ?? previous?.usual_space_id ?? null;
  const permissionMode = signed?.permission_mode ?? previous?.permission_mode ?? "ask";
  const dailyMinutes = signed?.daily_minutes_limit ?? previous?.daily_minutes_limit ?? 60;
  const dailyUsd = signed?.daily_usd_limit_cents ?? previous?.daily_usd_limit_cents ?? 0;
  const card =
    signed?.card ??
    previous?.card ??
    defaultBotCard({
      job: record.instructions,
      provider: record.provider,
      model: record.model,
      usual_space_id: usualSpaceId,
      default_device_id: defaultDeviceId,
      permission_mode: permissionMode,
      daily_minutes_limit: dailyMinutes,
      daily_usd_limit_cents: dailyUsd,
    });
  return {
    ...record,
    deviceId: defaultDeviceId,
    default_device_id: defaultDeviceId,
    usual_space_id: usualSpaceId,
    permission_mode: permissionMode,
    daily_minutes_limit: dailyMinutes,
    daily_usd_limit_cents: dailyUsd,
    card_version: signed?.card_version ?? previous?.card_version ?? 1,
    card,
    card_signature: signed?.card_signature ?? previous?.card_signature ?? "",
    signed_by_device_id: signed?.signed_by_device_id ?? previous?.signed_by_device_id ?? "",
    signed_at: signed?.signed_at ?? previous?.signed_at ?? null,
    requires_reconfirm: signed?.requires_reconfirm ?? previous?.requires_reconfirm ?? false,
    disabled_at: signed?.disabled_at ?? previous?.disabled_at ?? null,
    revision: signed?.revision ?? previous?.revision ?? 0,
  };
}

export function fromSignedBotRecord(
  signed: SignedBotRecord,
  account: string,
  known?: Pick<BotRecord, "deviceId" | "deviceName" | "locationOverride">,
): StoredBotRecord {
  const deviceId = signed.default_device_id ?? null;
  const same = deviceId && known?.deviceId === deviceId ? known : undefined;
  const createdAt = Date.parse(signed.created_at) || Date.now();
  const updatedAt = Date.parse(signed.updated_at) || createdAt;
  const base: BotRecord = {
    botId: signed.id,
    account,
    name: signed.name,
    avatar: signed.avatar || null,
    deviceId,
    deviceName: same?.deviceName || deviceId || "",
    locationOverride: same?.locationOverride ?? null,
    provider: signed.provider,
    model: signed.model,
    instructions: signed.instructions,
    sessionId: signed.thread_id,
    archived: Boolean(signed.archived_at),
    createdAt,
    updatedAt,
  };
  return hydrateStoredBot(base, signed);
}

interface BotsStoreState {
  account: string;
  botsById: Record<string, StoredBotRecord>;
  signedById: Record<string, SignedBotRecord>;
  /** The names of the owner's computers, by device ID. */
  computers: Readonly<Record<string, string>>;
  hydrated: boolean;
  hydrate: (account: string) => Promise<void>;
  nameComputers: (computers: Readonly<Record<string, string>>) => void;
  upsertBot: (input: UpsertBotInput) => Promise<StoredBotRecord>;
  applySignedBot: (signed: SignedBotRecord) => StoredBotRecord;
  /** The folder its computer says the Bot works in. */
  noteFolder: (botId: string, folder: string) => void;
  deleteBot: (botId: string) => Promise<void>;
  listBots: () => StoredBotRecord[];
}

function syncBotIntoSessionRegistry(bot: StoredBotRecord): void {
  const reg = useSessionRegistry.getState();
  const existing = reg.sessionsById[bot.sessionId];
  const deviceId = bot.deviceId ?? "";
  reg.upsertSession({
    sessionId: bot.sessionId,
    account: bot.account,
    workspaceId: botWorkspaceId(bot.botId),
    workspaceName: bot.name,
    checkoutId: "bot",
    checkoutLabel: bot.locationOverride || "Bot",
    activeDeviceId: deviceId,
    activeDeviceName:
      bot.deviceName || (deviceId === "local" ? "This computer" : deviceId || "Choose a device"),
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

const byId = (bots: readonly StoredBotRecord[]) =>
  Object.fromEntries(bots.map((bot) => [bot.botId, bot]));

const signedMapOf = (bots: readonly StoredBotRecord[]) =>
  Object.fromEntries(bots.map((bot) => [bot.botId, toSignedBotRecord(bot)]));

function isPersistedEntry(value: BotRecord | PersistedBotEntry): value is PersistedBotEntry {
  return "record" in value && typeof value.record === "object" && value.record !== null;
}

export const useBotsStore = create<BotsStoreState>((set, get) => {
  const named = (bot: StoredBotRecord): StoredBotRecord => ({
    ...bot,
    deviceName: (bot.deviceId ? get().computers[bot.deviceId] : "") || bot.deviceName,
  });

  return {
    account: "",
    botsById: {},
    signedById: {},
    computers: {},
    hydrated: false,

    async hydrate(account) {
      if (get().account !== account) {
        set({ account, botsById: {}, signedById: {}, hydrated: false });
      }
      const persistence = botsPersistencePort.maybe();
      if (!persistence || !account) {
        set({ hydrated: true });
        return;
      }
      const before = get().botsById;
      let bots: StoredBotRecord[] | null = null;
      if (persistence.listWithSigned) {
        const entries = await persistence.listWithSigned(account).catch(() => null);
        if (entries) {
          bots = entries
            .filter((entry) => entry.record?.botId && !entry.record.archived)
            .map((entry) =>
              named(hydrateStoredBot(entry.record, entry.signed, before[entry.record.botId])),
            );
        }
      } else {
        const rows = await persistence.list(account).catch(() => null);
        if (rows) {
          bots = rows
            .filter((row) => row?.botId && !row.archived)
            .map((row) => named(hydrateStoredBot(row, undefined, before[row.botId])));
        }
      }
      if (get().account !== account) return;
      if (!bots) {
        set({ hydrated: true });
        return;
      }
      bots.forEach(syncBotIntoSessionRegistry);
      const botsById = byId(bots);
      const signedById = signedMapOf(bots);
      for (const gone of Object.values(before)) {
        if (!botsById[gone.botId]) useSessionRegistry.getState().archiveSession(gone.sessionId);
      }
      set({ botsById, signedById, hydrated: true });
    },

    nameComputers(computers) {
      set({ computers });
      const bots = Object.values(get().botsById);
      const next = bots.map(named);
      if (next.every((bot, at) => bot.deviceName === bots[at]!.deviceName)) return;
      next.forEach(syncBotIntoSessionRegistry);
      set({ botsById: byId(next), signedById: signedMapOf(next) });
    },

    async upsertBot(input) {
      const now = Date.now();
      const existing = input.botId ? get().botsById[input.botId] : undefined;
      const rawDevice =
        input.default_device_id !== undefined
          ? input.default_device_id
          : input.deviceId !== undefined
            ? input.deviceId
            : (existing?.default_device_id ?? null);
      const defaultDeviceId = rawDevice?.trim() || null;
      const usualSpaceId =
        input.usual_space_id !== undefined
          ? input.usual_space_id
          : (existing?.usual_space_id ?? null);
      const permissionMode: BotPermissionMode =
        input.permission_mode ?? existing?.permission_mode ?? "ask";
      const dailyMinutes = input.daily_minutes_limit ?? existing?.daily_minutes_limit ?? 60;
      const dailyUsd = input.daily_usd_limit_cents ?? existing?.daily_usd_limit_cents ?? 0;
      const provider = input.provider.trim().toLowerCase() || "claude";
      const model = input.model?.trim() || "";
      const instructions = input.instructions?.trim() || "";
      const card: BotCardSpec =
        input.card ??
        (existing?.card
          ? {
              ...existing.card,
              job: instructions || existing.card.job,
              provider,
              model,
              usual_space_id: usualSpaceId,
              default_device_id: defaultDeviceId,
              permission_mode: permissionMode,
              daily_minutes_limit: dailyMinutes,
              daily_usd_limit_cents: dailyUsd,
            }
          : defaultBotCard({
              job: instructions,
              provider,
              model,
              usual_space_id: usualSpaceId,
              default_device_id: defaultDeviceId,
              permission_mode: permissionMode,
              daily_minutes_limit: dailyMinutes,
              daily_usd_limit_cents: dailyUsd,
            }));

      const record: StoredBotRecord = {
        botId: input.botId || createBotId(),
        account: input.account || get().account || "local",
        name: input.name.trim(),
        avatar: input.avatar ?? null,
        deviceId: defaultDeviceId,
        deviceName:
          input.deviceName?.trim() ||
          (defaultDeviceId ? get().computers[defaultDeviceId] || defaultDeviceId : ""),
        locationOverride: input.locationOverride?.trim() || null,
        provider,
        model,
        instructions,
        sessionId: input.sessionId || existing?.sessionId || createLogicalSessionId(),
        archived: false,
        createdAt: existing?.createdAt ?? now,
        updatedAt: now,
        default_device_id: defaultDeviceId,
        usual_space_id: usualSpaceId,
        permission_mode: permissionMode,
        daily_minutes_limit: dailyMinutes,
        daily_usd_limit_cents: dailyUsd,
        card_version: input.card_version ?? existing?.card_version ?? 1,
        card,
        card_signature: input.card_signature ?? existing?.card_signature ?? "",
        signed_by_device_id: input.signed_by_device_id ?? existing?.signed_by_device_id ?? "",
        signed_at: input.signed_at ?? existing?.signed_at ?? null,
        requires_reconfirm: input.requires_reconfirm ?? existing?.requires_reconfirm ?? false,
        disabled_at: input.disabled_at ?? existing?.disabled_at ?? null,
        revision: input.revision ?? existing?.revision ?? 0,
      };

      const signedPayload: SignedBotCardPayload = {
        usual_space_id: record.usual_space_id,
        permission_mode: record.permission_mode,
        daily_minutes_limit: record.daily_minutes_limit,
        daily_usd_limit_cents: record.daily_usd_limit_cents,
        card: record.card,
        card_version: record.card_version,
        card_signature: record.card_signature || undefined,
        signed_by_device_id: record.signed_by_device_id || undefined,
      };

      const persistence = botsPersistencePort.maybe();
      let persisted: StoredBotRecord = record;
      if (persistence) {
        const result = await persistence.upsert(record, existing, signedPayload);
        persisted = isPersistedEntry(result)
          ? named(hydrateStoredBot(result.record, result.signed, record))
          : named(hydrateStoredBot(result, undefined, record));
      }

      syncBotIntoSessionRegistry(persisted);
      set((state) => ({
        botsById: { ...state.botsById, [persisted.botId]: persisted },
        signedById: { ...state.signedById, [persisted.botId]: toSignedBotRecord(persisted) },
      }));
      return persisted;
    },

    applySignedBot(signed) {
      const existing = get().botsById[signed.id];
      const account = existing?.account || get().account || signed.owner_user_id || "local";
      const stored = named(fromSignedBotRecord(signed, account, existing));
      syncBotIntoSessionRegistry(stored);
      set((state) => ({
        botsById: { ...state.botsById, [stored.botId]: stored },
        signedById: { ...state.signedById, [stored.botId]: signed },
      }));
      return stored;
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
        const nextBots = { ...state.botsById };
        const nextSigned = { ...state.signedById };
        delete nextBots[botId];
        delete nextSigned[botId];
        return { botsById: nextBots, signedById: nextSigned };
      });
    },

    listBots() {
      return Object.values(get().botsById)
        .filter((bot) => !bot.archived)
        .sort((a, b) => b.updatedAt - a.updatedAt);
    },
  };
});
