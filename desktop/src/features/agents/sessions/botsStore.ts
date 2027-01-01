import { create } from "zustand";
import type {
  BotCardSpec,
  BotPermissionMode,
  SignedBotRecord,
} from "@misty/agent-kit/bots/botCardTypes";
import { botWorkspaceId, parseBotWorkspaceId, type BotRecord } from "@misty/agent-kit/bots/botIdentity";
import { botsPersistencePort } from "./persistencePort";
import { useSessionRegistry } from "./sessionRegistry";

export { botWorkspaceId, parseBotWorkspaceId, type BotRecord };

export interface StoredBotRecord extends BotRecord {
  defaultDeviceId: string | null;
  usualSpaceId: string | null;
  permissionMode: BotPermissionMode;
  dailyMinutesLimit: number;
  dailyUsdLimitCents: number;
  cardVersion: number;
  card: BotCardSpec;
  cardSignature: string;
  signedByDeviceId: string;
  signedAt: string | null;
  requiresReconfirm: boolean;
  disabledAt: string | null;
  /** The Bot that shares a big job out to the others. */
  isLead: boolean;
  revision: number;
}

export function createBotId(): string {
  const rand =
    typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
      ? crypto.randomUUID().replace(/-/g, "").slice(0, 12)
      : `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 8)}`;
  return `bot_${rand}`;
}

function defaultBotCard(input: {
  job?: string;
  provider?: string;
  model?: string;
  usualSpaceId?: string | null;
  defaultDeviceId?: string | null;
  permissionMode?: BotPermissionMode;
  dailyMinutesLimit?: number;
  dailyUsdLimitCents?: number;
}): BotCardSpec {
  return {
    job: input.job?.trim() ?? "",
    provider: input.provider?.trim().toLowerCase() || "claude",
    model: input.model?.trim() ?? "",
    usual_space_id: input.usualSpaceId ?? null,
    allowed_spaces: [],
    allowed_projects: [],
    sites: [],
    open_web_enabled: false,
    command_line_enabled: false,
    allowed_network_hosts: [],
    approved_actions: [],
    permission_mode: input.permissionMode ?? "ask",
    daily_minutes_limit: input.dailyMinutesLimit ?? 60,
    daily_usd_limit_cents: input.dailyUsdLimitCents ?? 0,
    default_device_id: input.defaultDeviceId ?? null,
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
    is_lead: bot.isLead,
    provider: bot.provider,
    model: bot.model,
    instructions: bot.instructions,
    default_device_id: bot.defaultDeviceId,
    usual_space_id: bot.usualSpaceId,
    permission_mode: bot.permissionMode,
    daily_minutes_limit: bot.dailyMinutesLimit,
    daily_usd_limit_cents: bot.dailyUsdLimitCents,
    card_version: bot.cardVersion,
    card: bot.card,
    card_signature: bot.cardSignature,
    signed_by_device_id: bot.signedByDeviceId,
    signed_at: bot.signedAt,
    requires_reconfirm: bot.requiresReconfirm,
    disabled_at: bot.disabledAt,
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
    signed?.default_device_id ?? record.deviceId ?? previous?.defaultDeviceId ?? null;
  const usualSpaceId = signed?.usual_space_id ?? previous?.usualSpaceId ?? null;
  const permissionMode = signed?.permission_mode ?? previous?.permissionMode ?? "ask";
  const dailyMinutes = signed?.daily_minutes_limit ?? previous?.dailyMinutesLimit ?? 60;
  const dailyUsd = signed?.daily_usd_limit_cents ?? previous?.dailyUsdLimitCents ?? 0;
  const card =
    signed?.card ??
    previous?.card ??
    defaultBotCard({
      job: record.instructions,
      provider: record.provider,
      model: record.model,
      usualSpaceId,
      defaultDeviceId,
      permissionMode,
      dailyMinutesLimit: dailyMinutes,
      dailyUsdLimitCents: dailyUsd,
    });
  return {
    ...record,
    deviceId: defaultDeviceId,
    defaultDeviceId,
    usualSpaceId,
    permissionMode,
    dailyMinutesLimit: dailyMinutes,
    dailyUsdLimitCents: dailyUsd,
    cardVersion: signed?.card_version ?? previous?.cardVersion ?? 1,
    card,
    cardSignature: signed?.card_signature ?? previous?.cardSignature ?? "",
    signedByDeviceId: signed?.signed_by_device_id ?? previous?.signedByDeviceId ?? "",
    signedAt: signed?.signed_at ?? previous?.signedAt ?? null,
    requiresReconfirm: signed?.requires_reconfirm ?? previous?.requiresReconfirm ?? false,
    disabledAt: signed?.disabled_at ?? previous?.disabledAt ?? null,
    isLead: signed?.is_lead ?? previous?.isLead ?? false,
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
  applySignedBot: (signed: SignedBotRecord) => StoredBotRecord;
  deleteBot: (botId: string) => Promise<void>;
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
            .filter((entry) => Boolean(entry.record?.botId))
            .map((entry) =>
              named(hydrateStoredBot(entry.record, entry.signed, before[entry.record.botId])),
            );
        }
      } else {
        const rows = await persistence.list(account).catch(() => null);
        if (rows) {
          bots = rows
            .filter((row) => Boolean(row?.botId))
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

    applySignedBot(signed) {
      const existing = get().botsById[signed.id];
      const account = existing?.account || get().account || signed.owner_user_id || "local";
      const read = named(fromSignedBotRecord(signed, account, existing));
      // The server doesn't know the face a Bot was given here until it is saved again.
      const stored = read.avatar || !existing?.avatar ? read : { ...read, avatar: existing.avatar };
      syncBotIntoSessionRegistry(stored);
      set((state) => ({
        botsById: { ...state.botsById, [stored.botId]: stored },
        signedById: { ...state.signedById, [stored.botId]: signed },
      }));
      return stored;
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
  };
});
