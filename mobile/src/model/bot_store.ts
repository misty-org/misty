import { botWorkspaceId, type BotRecord } from "@misty/work/bots/bot_identity";
import { deleteServerBot, listServerBots, recordOfServerBot, saveBot } from "@misty/work/bots/bots_api";
import { fromDurableDelegation, fromDurableSchedule, makeBotId, type BotDelegationRecord, type BotScheduleInput, type BotScheduleRecord } from "@misty/work/bots/bot_records";
import { createDelegations, delegationIsOpen, type DispatchDelegationInput } from "@misty/work/bots/delegations";
import { endBotSchedules, refreshBotSchedules, saveBotSchedule } from "@misty/work/bots/schedules";
import type { EngineId } from "@misty/work/engines/engine_names";
import { hostBotScheduleDelete, hostBotScheduleRun, hostBotScheduleSetEnabled, hostBotStateGet, hostProvidersProbe } from "@misty/work/host/host_requests";
import type { ApprovalDecisionValue, HostProviderStatus } from "@misty/work/host/host_types";
import { useEffect } from "react";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { reasonOf } from "./asked";
import { keptOnPhone } from "./kept";
import { blank } from "./sample";
import { server } from "./server";
import { useStore } from "./store";

type BotStore = {
  bots: BotRecord[];
  /** The list was read from the server. Until then it holds what the phone kept. */
  loaded?: boolean;
  problem?: string;
  /** What Bots handed to workspaces, and when they start on their own, as their computers said last. */
  handed: Record<string, BotDelegationRecord>;
  schedules: Record<string, BotScheduleRecord>;
  /** When each Bot's computer was last read, and why it couldn't be. */
  read: Record<string, { loading?: boolean; problem?: string; at?: number }>;
  /** The agents each computer has and whether they are signed in. */
  providers: Record<string, HostProviderStatus[]>;
  load: () => Promise<void>;
  save: (bot: BotRecord) => Promise<void>;
  remove: (bot: BotRecord) => Promise<void>;
  /** Reads what only the Bot's computer knows. */
  sync: (bot: BotRecord) => Promise<void>;
  probe: (computerId: string, refresh?: boolean) => Promise<void>;
  handOff: (input: DispatchDelegationInput) => Promise<BotDelegationRecord>;
  answer: (id: string, requestId: string, decision: ApprovalDecisionValue, note?: string) => Promise<void>;
  cancel: (id: string) => Promise<void>;
  saveSchedule: (bot: BotRecord, input: BotScheduleInput) => Promise<void>;
  setScheduleOn: (schedule: BotScheduleRecord, on: boolean) => Promise<void>;
  removeSchedule: (schedule: BotScheduleRecord) => Promise<void>;
  runSchedule: (schedule: BotScheduleRecord) => Promise<void>;
};

const computerOf = (id: string) => useStore.getState().computers.find((item) => item.id === id);
const byId = <T>(records: readonly T[], idOf: (record: T) => string) => Object.fromEntries(records.map((record) => [idOf(record), record]));

/** A Bot that isn't saved yet. */
export const newBot = (): BotRecord => {
  const { computers } = useStore.getState();
  const computer = computers.find((item) => item.online) ?? computers[0];
  return {
    botId: makeBotId("bot"),
    sessionId: makeBotId("sess"),
    account: "me",
    name: "",
    avatar: null,
    deviceId: computer?.id ?? "",
    deviceName: computer?.name ?? "",
    locationOverride: null,
    provider: "claude",
    model: "",
    instructions: "",
    archived: false,
    createdAt: Date.now(),
    updatedAt: Date.now(),
  };
};

/** The Bots' threads are conversations like any other. One that never ran has nothing on the server yet. */
function openThreads(bots: readonly BotRecord[]) {
  const { conversations } = useStore.getState();
  const known = new Map(conversations.map((item) => [item.id, item]));
  const missing = bots.filter((bot) => !known.has(bot.sessionId));
  const named = new Map(bots.map((bot) => [bot.sessionId, bot]));
  useStore.setState({
    conversations: [
      ...conversations.map((item) => {
        const bot = named.get(item.id);
        return bot ? { ...item, title: bot.name, device_id: bot.deviceId } : item;
      }),
      // A Bot's agent can be one that conversations don't offer.
      ...missing.map((bot) => ({ ...blank(bot.sessionId, botWorkspaceId(bot.botId), bot.deviceId, bot.provider as EngineId), title: bot.name, loaded: true })),
    ],
  });
}

export const useBots = create<BotStore>()(
  persist(
    (set, get) => {
      const putBots = (bots: BotRecord[]) => {
        set({ bots });
        openThreads(bots);
      };
      const putSchedules = (records: readonly BotScheduleRecord[]) => set((state) => ({ schedules: { ...state.schedules, ...byId(records, (item) => item.id) } }));
      const delegations = createDelegations(
        {
          all: () => Object.values(get().handed),
          put: (record) => set((state) => ({ handed: { ...state.handed, [record.delegationId]: record } })),
        },
        computerOf,
      );
      return {
        bots: [],
        handed: {},
        schedules: {},
        read: {},
        providers: {},
        load: async () => {
          set({ problem: undefined });
          try {
            const rows = await listServerBots(server);
            const known = byId(get().bots, (item) => item.botId);
            const bots = rows
              .filter((row) => !row.archived_at)
              .map((row) => {
                const bot = recordOfServerBot(row, "me", known[row.id]);
                return { ...bot, deviceName: computerOf(bot.deviceId)?.name ?? bot.deviceName };
              });
            putBots(bots);
            set({ loaded: true });
            // So the list shows a Bot whose handed-off work needs its owner.
            for (const bot of bots) if (computerOf(bot.deviceId)?.online) void get().sync(bot);
          } catch (reason) {
            set({ problem: reasonOf(reason) });
          }
        },
        save: async (bot) => {
          const { bots, schedules } = get();
          const before = bots.find((item) => item.botId === bot.botId);
          await saveBot(server, bot, before);
          putBots([...bots.filter((item) => item !== before), { ...bot, updatedAt: Date.now() }]);
          if (!before || !computerOf(bot.deviceId)?.online) return;
          const known = Object.values(schedules).filter((item) => item.botId === bot.botId);
          putSchedules(await refreshBotSchedules(bot, known));
        },
        remove: async (bot) => {
          const mine = Object.values(get().schedules).filter((item) => item.botId === bot.botId);
          await endBotSchedules(bot, mine);
          await deleteServerBot(server, bot);
          set((state) => ({
            bots: state.bots.filter((item) => item.botId !== bot.botId),
            schedules: Object.fromEntries(Object.entries(state.schedules).filter(([, item]) => item.botId !== bot.botId)),
          }));
          useStore.setState((state) => ({ conversations: state.conversations.filter((item) => item.id !== bot.sessionId) }));
        },
        sync: async (bot) => {
          const note = (entry: BotStore["read"][string]) => set((state) => ({ read: { ...state.read, [bot.botId]: { ...state.read[bot.botId], ...entry } } }));
          note({ loading: true, problem: undefined });
          try {
            const saved = await hostBotStateGet(bot.deviceId, bot.botId);
            const others = <T extends { botId: string; botHostDeviceId?: string }>(records: Record<string, T>) =>
              Object.fromEntries(Object.entries(records).filter(([, item]) => item.botId !== bot.botId || item.botHostDeviceId !== bot.deviceId));
            const handed = saved.delegations.map((item) => fromDurableDelegation(item, bot.deviceId));
            const folder = saved.folders?.[bot.sessionId];
            set((state) => ({
              handed: { ...others(state.handed), ...byId(handed, (item) => item.delegationId) },
              schedules: { ...others(state.schedules), ...byId(saved.schedules.map((item) => fromDurableSchedule(item, bot.deviceId)), (item) => item.id) },
              bots: folder === undefined ? state.bots : state.bots.map((item) => (item.botId === bot.botId ? { ...item, locationOverride: folder || null } : item)),
            }));
            note({ loading: false, at: Date.now() });
            // Its computer can't be reached now; what is known of the work stays.
            for (const item of handed) if (delegationIsOpen(item)) void delegations.watch(item.delegationId).catch(() => undefined);
          } catch (reason) {
            note({ loading: false, problem: reasonOf(reason) });
          }
        },
        probe: async (computerId, refresh) => {
          const { providers } = await hostProvidersProbe(computerId, refresh);
          set((state) => ({ providers: { ...state.providers, [computerId]: providers } }));
        },
        handOff: delegations.dispatch,
        answer: delegations.answer,
        cancel: delegations.cancel,
        saveSchedule: async (bot, input) => putSchedules([await saveBotSchedule(bot, input)]),
        setScheduleOn: async ({ id, botHostDeviceId = "" }, on) => {
          const { schedule } = await hostBotScheduleSetEnabled(botHostDeviceId, id, on);
          putSchedules([fromDurableSchedule(schedule, botHostDeviceId)]);
        },
        removeSchedule: async ({ id, botHostDeviceId = "" }) => {
          await hostBotScheduleDelete(botHostDeviceId, id);
          set(({ schedules: { [id]: _, ...schedules } }) => ({ schedules }));
        },
        runSchedule: async ({ id, prompt, botId, botHostDeviceId = "" }) => {
          await hostBotScheduleRun(botHostDeviceId, id);
          const bot = get().bots.find((item) => item.botId === botId);
          if (bot) useStore.getState().ran(bot.sessionId, prompt);
        },
      };
    },
    {
      name: "bots",
      storage: keptOnPhone(),
      partialize: ({ bots, handed, schedules }) => ({ bots, handed, schedules }),
    },
  ),
);

/** A Bot, the computer it runs on, and what is known of the two. Its page keeps this up to date. */
export function useBot(id: string) {
  const bot = useBots((state) => state.bots.find((item) => item.botId === id));
  const computer = useStore((state) => state.computers.find((item) => item.id === bot?.deviceId));
  const agent = useBots((state) => state.providers[bot?.deviceId ?? ""]?.find((item) => item.id === bot?.provider));
  const read = useBots((state) => state.read[id]);
  return { bot, computer, agent, read, name: computer?.name ?? bot?.deviceName ?? "Its computer" };
}

/** Reads what the Bot's computer knows whenever its page opens or that computer wakes up. */
export function useBotSync(id: string) {
  const { bot, computer } = useBot(id);
  const online = Boolean(computer?.online);
  const at = bot?.deviceId;
  useEffect(() => {
    const now = useBots.getState().bots.find((item) => item.botId === id);
    if (!online || !now) return;
    void useBots.getState().sync(now);
    void useBots.getState().probe(now.deviceId).catch(() => undefined);
  }, [at, id, online]);
}
