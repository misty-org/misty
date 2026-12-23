import { create } from "zustand";
import {
  computerDevicesOf,
  useHostsStore,
  hostBotScheduleDelete,
  hostBotScheduleRun,
  hostBotScheduleSetEnabled,
  hostBotStateGet,
  type ApprovalDecisionValue,
  type HostScheduledRun,
  type HostStreamEvent,
} from "@/features/account/remote_devices";
import type { StructuredRunDescriptor } from "@/features/agents/transcript";
import { useBotsStore, type BotRecord } from "@/features/sessions";
import {
  withEvent,
  withRun,
  withSavedRuns,
  withScheduledRuns,
  type BotThreadRun,
  type BotThreadState,
} from "@misty/work/bots/bot_runs";
import {
  fromDurableDelegation,
  fromDurableSchedule,
  type BotDelegationRecord,
  type BotScheduleInput,
  type BotScheduleRecord,
} from "@misty/work/bots/bot_records";
import { hostBotFolderSet } from "@misty/work/host/host_requests";
import { createDelegations, type DispatchDelegationInput } from "@misty/work/bots/delegations";
import { endBotSchedules, refreshBotSchedules, saveBotSchedule } from "@misty/work/bots/schedules";
import type { ConversationTurn } from "@misty/work/conversation/saved_turns";
import {
  readPersistedSnapshot,
  writePersistedSnapshot,
  type PersistedBotControllerSnapshot,
} from "./bot_snapshot";

interface BotControllerStoreState extends PersistedBotControllerSnapshot {
  reconciledAfterRestartByBotId: Record<string, boolean>;

  syncFromBotHost: (botId: string, botHostDeviceId: string) => Promise<void>;
  hydrateFromStorage: () => void;
  resetAll: () => void;

  /** Puts runs a schedule started into the Bot's thread, once each. */
  showScheduledRuns: (botId: string, runs: HostScheduledRun[]) => void;

  /** Puts in what this computer kept from before Bots' threads were on the server. */
  seedBotRuns: (botId: string, runs: BotThreadRun[]) => void;
  /** Puts in the turns the server has, from every device. */
  showSavedTurns: (botId: string, turns: readonly ConversationTurn[]) => void;
  startBotRun: (botId: string, run: StructuredRunDescriptor, requestId: string) => void;
  rekeyBotRun: (botId: string, fromRunId: string, toRunId: string) => void;
  appendBotEvent: (
    botId: string,
    runId: string,
    kind: string,
    payload: Record<string, unknown>,
  ) => void;

  dispatchDelegation: (input: DispatchDelegationInput) => Promise<BotDelegationRecord>;
  handleDelegationStreamEvent: (delegationId: string, ev: HostStreamEvent) => void;
  answerDelegationApproval: (
    delegationId: string,
    requestId: string,
    decision: ApprovalDecisionValue,
    note?: string,
  ) => Promise<void>;
  cancelDelegation: (delegationId: string) => Promise<void>;
  listDelegations: (botId: string) => BotDelegationRecord[];

  saveSchedule: (bot: BotRecord, input: BotScheduleInput) => Promise<void>;
  refreshSchedules: (bot: BotRecord) => Promise<void>;
  setScheduleEnabled: (scheduleId: string, enabled: boolean) => Promise<void>;
  deleteSchedule: (scheduleId: string) => Promise<void>;
  /** Deletes a Bot for all of the owner's devices, and what would start it on its own. */
  deleteBot: (botId: string) => Promise<void>;
  runScheduleNow: (scheduleId: string) => Promise<void>;
  listSchedules: (botId: string) => BotScheduleRecord[];
}

const newest = <T extends { createdAt: number }>(records: T[]) =>
  records.sort((a, b) => b.createdAt - a.createdAt);

const computerNamed = (id: string) => {
  const host = computerDevicesOf(useHostsStore.getState().devices).find((item) => item.id === id);
  return host && { name: host.name, online: Boolean(host.online && host.remote_control) };
};

export const useBotControllerStore = create<BotControllerStoreState>((set, get) => {
  /** Changes what is kept on this computer too, so it is there after a restart. */
  const keep = (change: Partial<PersistedBotControllerSnapshot>) => {
    set(change);
    const { threadsByBotId, delegationsById, schedulesById } = get();
    writePersistedSnapshot({ threadsByBotId, delegationsById, schedulesById });
  };
  const changeThread = (botId: string, change: (thread: BotThreadState) => BotThreadState) => {
    const { threadsByBotId } = get();
    const thread = threadsByBotId[botId] ?? { botId, runs: [], activeRunId: null };
    const next = change(thread);
    if (next !== thread) keep({ threadsByBotId: { ...threadsByBotId, [botId]: next } });
  };
  const putSchedules = (records: readonly BotScheduleRecord[]) =>
    set((state) => ({
      schedulesById: {
        ...state.schedulesById,
        ...Object.fromEntries(records.map((record) => [record.id, record])),
      },
    }));
  const delegations = createDelegations(
    {
      all: () => Object.values(get().delegationsById),
      put: (record) =>
        keep({ delegationsById: { ...get().delegationsById, [record.delegationId]: record } }),
    },
    computerNamed,
  );

  return {
    ...readPersistedSnapshot(),
    reconciledAfterRestartByBotId: {},

    async syncFromBotHost(botId, botHostDeviceId) {
      if (!botId || !botHostDeviceId) return;
      const snap = await hostBotStateGet(botHostDeviceId, botId);
      const others = <T extends { botId: string; botHostDeviceId?: string }>(
        records: Record<string, T>,
      ) =>
        Object.entries(records).filter(
          ([, item]) => item.botId !== botId || item.botHostDeviceId !== botHostDeviceId,
        );
      // What was deleted on another device is gone here too.
      set((state) => ({
        delegationsById: Object.fromEntries([
          ...others(state.delegationsById),
          ...(snap.delegations ?? []).map((item) => {
            const record = fromDurableDelegation(item, botHostDeviceId);
            return [record.delegationId, record] as const;
          }),
        ]),
        schedulesById: Object.fromEntries([
          ...others(state.schedulesById),
          ...(snap.schedules ?? []).map((item) => {
            const record = fromDurableSchedule(item, botHostDeviceId);
            return [record.id, record] as const;
          }),
        ]),
        reconciledAfterRestartByBotId: {
          ...state.reconciledAfterRestartByBotId,
          [botId]: Boolean(snap.reconciled_after_restart),
        },
      }));
      const bot = useBotsStore.getState().botsById[botId];
      const folder = bot && snap.folders?.[bot.sessionId];
      if (folder !== undefined) useBotsStore.getState().noteFolder(botId, folder);
      else if (bot?.locationOverride && bot.deviceId === botHostDeviceId)
        // Set before the Bot's computer kept it itself.
        await hostBotFolderSet(botHostDeviceId, bot.sessionId, bot.locationOverride).catch(
          () => undefined,
        );
      get().showScheduledRuns(botId, snap.scheduled_runs ?? []);
    },

    hydrateFromStorage: () => set(readPersistedSnapshot()),

    resetAll() {
      delegations.closeAll();
      keep({ threadsByBotId: {}, delegationsById: {}, schedulesById: {} });
    },

    seedBotRuns: (botId, runs) =>
      changeThread(botId, (thread) => {
        // These have no server copy, so only what is older than the thread is missing from it.
        const known = new Set(thread.runs.map((entry) => entry.run.id));
        const first = thread.runs.find((entry) => !entry.scheduled)?.run.created_at ?? "9";
        const missing = runs.filter(
          ({ run }) => !known.has(run.id) && (run.created_at ?? "") < first,
        );
        return missing.length ? { ...thread, runs: [...missing, ...thread.runs] } : thread;
      }),

    showSavedTurns: (botId, turns) => {
      if (turns.length) changeThread(botId, (thread) => withSavedRuns(thread, turns));
    },

    startBotRun: (botId, run, requestId) =>
      changeThread(botId, (thread) =>
        thread.runs.some((entry) => entry.requestId === requestId)
          ? thread
          : withRun(thread, run, requestId),
      ),

    rekeyBotRun(botId, fromRunId, toRunId) {
      if (!fromRunId || !toRunId || fromRunId === toRunId) return;
      changeThread(botId, (thread) => ({
        ...thread,
        activeRunId: thread.activeRunId === fromRunId ? toRunId : thread.activeRunId,
        runs: thread.runs
          // The server's copy of this run can be here already, under its own ID.
          .filter((entry) => entry.run.id !== toRunId)
          .map((entry) =>
            entry.run.id === fromRunId
              ? {
                  ...entry,
                  run: { ...entry.run, id: toRunId },
                  events: entry.events.map((event) => ({ ...event, run_id: toRunId })),
                }
              : entry,
          ),
      }));
    },

    appendBotEvent: (botId, runId, kind, payload) =>
      changeThread(botId, (thread) => withEvent(thread, runId, kind, payload)),

    showScheduledRuns(botId, runs) {
      const bot = useBotsStore.getState().botsById[botId];
      if (bot && runs.length) changeThread(botId, (thread) => withScheduledRuns(thread, runs, bot));
    },

    dispatchDelegation: delegations.dispatch,
    handleDelegationStreamEvent: delegations.hear,
    answerDelegationApproval: delegations.answer,
    cancelDelegation: delegations.cancel,
    listDelegations: (botId) =>
      newest(Object.values(get().delegationsById).filter((item) => item.botId === botId)),

    async saveSchedule(bot, input) {
      putSchedules([await saveBotSchedule(bot, input)]);
    },

    async refreshSchedules(bot) {
      putSchedules(await refreshBotSchedules(bot, get().listSchedules(bot.botId)));
    },

    async setScheduleEnabled(scheduleId, enabled) {
      const host = get().schedulesById[scheduleId]?.botHostDeviceId;
      if (!host) return;
      const { schedule } = await hostBotScheduleSetEnabled(host, scheduleId, enabled);
      putSchedules([fromDurableSchedule(schedule, host)]);
    },

    async deleteSchedule(scheduleId) {
      const { [scheduleId]: schedule, ...left } = get().schedulesById;
      if (schedule?.botHostDeviceId)
        await hostBotScheduleDelete(schedule.botHostDeviceId, scheduleId);
      set({ schedulesById: left });
    },

    async deleteBot(botId) {
      const bots = useBotsStore.getState();
      const bot = bots.botsById[botId];
      if (bot) await endBotSchedules(bot, get().listSchedules(botId));
      await bots.deleteBot(botId);
      set((state) => ({
        schedulesById: Object.fromEntries(
          Object.entries(state.schedulesById).filter(([, item]) => item.botId !== botId),
        ),
      }));
    },

    async runScheduleNow(scheduleId) {
      const schedule = get().schedulesById[scheduleId];
      if (!schedule?.botHostDeviceId) return;
      const { run } = await hostBotScheduleRun(schedule.botHostDeviceId, scheduleId);
      get().showScheduledRuns(schedule.botId, [run]);
    },

    listSchedules: (botId) =>
      newest(Object.values(get().schedulesById).filter((item) => item.botId === botId)),
  };
});
