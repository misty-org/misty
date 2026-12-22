import { create } from "zustand";
import {
  computerDevicesOf,
  useHostsStore,
  type HostStreamEvent,
  type HostStreamHandle,
  type HostSubscribeInitial,
  hostBotDelegationAnswer,
  hostBotDelegationCancel,
  hostBotDelegationDispatch,
  hostBotDelegationEvent,
  hostBotScheduleDelete,
  hostBotScheduleRun,
  hostBotScheduleSetEnabled,
  hostBotScheduleUpsert,
  hostBotStateGet,
  hostRemoteTurnAnswer,
  hostRemoteTurnStart,
  hostStopTurn,
  hostSubscribe,
  type ApprovalDecisionValue,
  type HostScheduledRun,
  type RequestAnswer,
} from "@/features/account/remote_devices";
import type { StructuredRunDescriptor } from "@/features/agents/transcript";
import { useBotsStore, type BotRecord } from "@/features/sessions";
import {
  botRunEvent,
  withEvent,
  withRun,
  withScheduledRuns,
  type BotThreadRun,
  type BotThreadState,
} from "@/features/agents/bot_runs";
import {
  fromDurableDelegation,
  fromDurableSchedule,
  makeBotId,
  type BotDelegationRecord,
  type BotDelegationStatus,
  type BotScheduleInput,
  type BotScheduleRecord,
} from "./bot_records";
import {
  readPersistedSnapshot,
  writePersistedSnapshot,
  type PersistedBotControllerSnapshot,
} from "./bot_snapshot";

export interface DispatchDelegationInput {
  botId: string;
  /** Dedicated Bot computer C that owns authoritative delegation state. */
  botHostDeviceId?: string;
  parentRequestId: string;
  childRequestId?: string;
  targetDeviceId: string;
  targetDeviceName?: string;
  targetWorkspaceId: string;
  targetWorkspaceName: string;
  targetSessionId: string;
  provider: string;
  model?: string;
  location?: string;
  instructions?: string;
  prompt: string;
}

const delegationStreams = new Map<string, HostStreamHandle<HostSubscribeInitial>>();

function asString(value: unknown): string | undefined {
  return typeof value === "string" ? value : undefined;
}

interface BotControllerStoreState {
  threadsByBotId: Record<string, BotThreadState>;
  delegationsById: Record<string, BotDelegationRecord>;
  schedulesById: Record<string, BotScheduleRecord>;
  reconciledAfterRestartByBotId: Record<string, boolean>;

  syncFromBotHost: (botId: string, botHostDeviceId: string) => Promise<void>;
  hydrateFromStorage: () => void;
  resetAll: () => void;

  /** Puts runs a schedule started into the Bot's thread, once each. */
  showScheduledRuns: (botId: string, runs: HostScheduledRun[]) => void;

  // Bot main thread lifecycle
  seedBotRuns: (botId: string, runs: BotThreadRun[]) => void;
  startBotRun: (botId: string, run: StructuredRunDescriptor, requestId: string) => void;
  rekeyBotRun: (botId: string, fromRunId: string, toRunId: string) => void;
  appendBotEvent: (
    botId: string,
    runId: string,
    kind: string,
    payload: Record<string, unknown>,
  ) => void;
  markBotRunPersisted: (botId: string, runId: string, turnSeq: number) => void;

  // Cross-device delegation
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

  // Recurring schedules (authoritative on Bot host C when botHostDeviceId is set)
  /** Saves a schedule on the Bot's computer, with what that computer needs to start the Bot. */
  saveSchedule: (bot: BotRecord, input: BotScheduleInput) => Promise<void>;
  /** Tells the computer about a changed Bot, so its schedules start the new one. */
  refreshSchedules: (bot: BotRecord) => Promise<void>;
  setScheduleEnabled: (scheduleId: string, enabled: boolean) => Promise<void>;
  deleteSchedule: (scheduleId: string) => Promise<void>;
  runScheduleNow: (scheduleId: string) => Promise<void>;
  listSchedules: (botId: string) => BotScheduleRecord[];
}

function persistStore(
  state: Pick<BotControllerStoreState, "threadsByBotId" | "delegationsById" | "schedulesById">,
) {
  writePersistedSnapshot({
    threadsByBotId: state.threadsByBotId,
    delegationsById: state.delegationsById,
    schedulesById: state.schedulesById,
  });
}

function withThread(
  state: Pick<BotControllerStoreState, "threadsByBotId" | "delegationsById" | "schedulesById">,
  thread: BotThreadState,
): Pick<BotControllerStoreState, "threadsByBotId"> {
  const threadsByBotId = { ...state.threadsByBotId, [thread.botId]: thread };
  persistStore({ ...state, threadsByBotId });
  return { threadsByBotId };
}

function closeDelegationStream(delegationId: string) {
  const handle = delegationStreams.get(delegationId);
  if (handle) {
    delegationStreams.delete(delegationId);
    handle.close();
  }
}

const initialSnapshot = readPersistedSnapshot();

export const useBotControllerStore = create<BotControllerStoreState>((set, get) => ({
  threadsByBotId: initialSnapshot.threadsByBotId,
  delegationsById: initialSnapshot.delegationsById,
  schedulesById: initialSnapshot.schedulesById,
  reconciledAfterRestartByBotId: {},

  async syncFromBotHost(botId, botHostDeviceId) {
    if (!botId || !botHostDeviceId) return;
    const snap = await hostBotStateGet(botHostDeviceId, botId);
    set((state) => {
      const nextDelegations = { ...state.delegationsById };
      for (const item of snap.delegations ?? []) {
        const mapped = fromDurableDelegation(item, botHostDeviceId);
        nextDelegations[mapped.delegationId] = mapped;
      }
      const nextSchedules = { ...state.schedulesById };
      for (const sched of snap.schedules ?? []) {
        const mapped = fromDurableSchedule(sched, botHostDeviceId);
        nextSchedules[mapped.id] = mapped;
      }
      return {
        delegationsById: nextDelegations,
        schedulesById: nextSchedules,
        reconciledAfterRestartByBotId: {
          ...state.reconciledAfterRestartByBotId,
          [botId]: Boolean(snap.reconciled_after_restart),
        },
      };
    });
    get().showScheduledRuns(botId, snap.scheduled_runs ?? []);
  },

  hydrateFromStorage() {
    const snap = readPersistedSnapshot();
    set({
      threadsByBotId: snap.threadsByBotId,
      delegationsById: snap.delegationsById,
      schedulesById: snap.schedulesById,
    });
  },

  resetAll() {
    for (const id of [...delegationStreams.keys()]) {
      closeDelegationStream(id);
    }
    const empty: PersistedBotControllerSnapshot = {
      threadsByBotId: {},
      delegationsById: {},
      schedulesById: {},
    };
    set(empty);
    writePersistedSnapshot(empty);
  },

  seedBotRuns(botId, runs) {
    set((state) => {
      const existing = state.threadsByBotId[botId];
      // History is only for a thread this device knows nothing of but its scheduled runs.
      if (existing?.runs.some((entry) => !entry.scheduled)) return state;
      return withThread(state, {
        botId,
        runs: [...runs, ...(existing?.runs ?? [])],
        activeRunId: existing?.activeRunId ?? null,
      });
    });
  },

  startBotRun(botId, run, requestId) {
    set((state) => {
      const current = state.threadsByBotId[botId] ?? { botId, runs: [], activeRunId: null };
      if (current.runs.some((entry) => entry.requestId === requestId)) return state;
      return withThread(state, withRun(current, run, requestId));
    });
  },

  rekeyBotRun(botId, fromRunId, toRunId) {
    if (!fromRunId || !toRunId || fromRunId === toRunId) return;
    set((state) => {
      const current = state.threadsByBotId[botId];
      if (!current) return state;
      const nextRuns = current.runs.map((entry) =>
        entry.run.id === fromRunId
          ? {
              ...entry,
              run: { ...entry.run, id: toRunId },
              events: entry.events.map((ev) => ({ ...ev, run_id: toRunId })),
            }
          : entry,
      );
      const nextThreads = {
        ...state.threadsByBotId,
        [botId]: {
          ...current,
          runs: nextRuns,
          activeRunId: current.activeRunId === fromRunId ? toRunId : current.activeRunId,
        },
      };
      persistStore({ ...state, threadsByBotId: nextThreads });
      return { threadsByBotId: nextThreads };
    });
  },

  appendBotEvent(botId, runId, kind, payload) {
    set((state) => {
      const current = state.threadsByBotId[botId];
      return current ? withThread(state, withEvent(current, runId, kind, payload)) : state;
    });
  },

  markBotRunPersisted(botId, runId, turnSeq) {
    set((state) => {
      const current = state.threadsByBotId[botId];
      if (!current) return state;
      const nextRuns = current.runs.map((entry) =>
        entry.run.id === runId ? { ...entry, persistedTurnSeq: turnSeq } : entry,
      );
      const nextThreads = {
        ...state.threadsByBotId,
        [botId]: { ...current, runs: nextRuns },
      };
      persistStore({ ...state, threadsByBotId: nextThreads });
      return { threadsByBotId: nextThreads };
    });
  },

  async dispatchDelegation(input) {
    const childRequestId =
      input.childRequestId?.trim() ||
      `del_${input.parentRequestId}_${input.targetDeviceId}_${input.targetWorkspaceId}`;

    // Idempotent: never dispatch duplicate child run for the same childRequestId.
    const existing = Object.values(get().delegationsById).find(
      (d) =>
        d.botId === input.botId &&
        d.parentRequestId === input.parentRequestId &&
        d.childRequestId === childRequestId,
    );
    if (existing) {
      return existing;
    }

    const now = Date.now();
    const delegationId = makeBotId("dlg");
    const runId = makeBotId("drun");
    const hosts = computerDevicesOf(useHostsStore.getState().devices);
    const targetHost = hosts.find((h) => h.id === input.targetDeviceId);
    const targetDeviceName =
      input.targetDeviceName?.trim() || targetHost?.name || input.targetDeviceId;
    const isOnline = Boolean(targetHost?.online && targetHost?.remote_control);

    // If target device is offline or revoked, record offline_blocked cleanly with NO fallback.
    if (!isOnline) {
      let blockedRecord: BotDelegationRecord = {
        delegationId,
        botId: input.botId,
        botHostDeviceId: input.botHostDeviceId,
        parentRequestId: input.parentRequestId,
        childRequestId,
        runId,
        targetDeviceId: input.targetDeviceId,
        targetDeviceName,
        targetWorkspaceId: input.targetWorkspaceId,
        targetWorkspaceName: input.targetWorkspaceName,
        targetSessionId: input.targetSessionId,
        provider: input.provider,
        model: input.model,
        location: input.location,
        prompt: input.prompt,
        status: "offline_blocked",
        output: "",
        error: `Target device "${targetDeviceName}" is offline or remote control is disabled. No fallback device was used.`,
        pendingApprovals: [],
        createdAt: now,
        updatedAt: now,
      };
      if (input.botHostDeviceId) {
        const durable = await hostBotDelegationDispatch(input.botHostDeviceId, {
          delegation_id: delegationId,
          bot_id: input.botId,
          parent_request_id: input.parentRequestId,
          child_request_id: childRequestId,
          run_id: runId,
          target_device_id: input.targetDeviceId,
          target_device_name: targetDeviceName,
          target_workspace_id: input.targetWorkspaceId,
          target_workspace_name: input.targetWorkspaceName,
          target_session_id: input.targetSessionId,
          provider: input.provider,
          model: input.model,
          location: input.location,
          prompt: input.prompt,
          target_online: false,
          target_revoked: !targetHost,
        }).catch(() => null);
        if (durable?.delegation) {
          blockedRecord = fromDurableDelegation(durable.delegation, input.botHostDeviceId);
        }
      }
      set((state) => {
        const next = { ...state.delegationsById, [blockedRecord.delegationId]: blockedRecord };
        persistStore({ ...state, delegationsById: next });
        return { delegationsById: next };
      });
      return blockedRecord;
    }

    // Persist delegation durably on Bot host C BEFORE calling hostRemoteTurnStart (idempotent recovery).
    let initialRecord: BotDelegationRecord = {
      delegationId,
      botId: input.botId,
      botHostDeviceId: input.botHostDeviceId,
      parentRequestId: input.parentRequestId,
      childRequestId,
      runId,
      targetDeviceId: input.targetDeviceId,
      targetDeviceName,
      targetWorkspaceId: input.targetWorkspaceId,
      targetWorkspaceName: input.targetWorkspaceName,
      targetSessionId: input.targetSessionId,
      provider: input.provider,
      model: input.model,
      location: input.location,
      prompt: input.prompt,
      status: "accepted",
      output: "",
      pendingApprovals: [],
      createdAt: now,
      updatedAt: now,
    };

    if (input.botHostDeviceId) {
      const durable = await hostBotDelegationDispatch(input.botHostDeviceId, {
        delegation_id: delegationId,
        bot_id: input.botId,
        parent_request_id: input.parentRequestId,
        child_request_id: childRequestId,
        run_id: runId,
        target_device_id: input.targetDeviceId,
        target_device_name: targetDeviceName,
        target_workspace_id: input.targetWorkspaceId,
        target_workspace_name: input.targetWorkspaceName,
        target_session_id: input.targetSessionId,
        provider: input.provider,
        model: input.model,
        location: input.location,
        prompt: input.prompt,
        target_online: true,
        target_revoked: false,
      }).catch(() => null);
      if (durable?.delegation) {
        initialRecord = fromDurableDelegation(durable.delegation, input.botHostDeviceId);
        if (durable.idempotent_replay) {
          set((state) => ({
            delegationsById: {
              ...state.delegationsById,
              [initialRecord.delegationId]: initialRecord,
            },
          }));
          return initialRecord;
        }
      }
    }

    set((state) => {
      const next = { ...state.delegationsById, [delegationId]: initialRecord };
      persistStore({ ...state, delegationsById: next });
      return { delegationsById: next };
    });

    // Subscribe to target device structured events before dispatching the turn.
    try {
      const handle = await hostSubscribe(input.targetDeviceId, {
        onData: (ev) => {
          get().handleDelegationStreamEvent(delegationId, ev);
        },
        onClose: (reason) => {
          delegationStreams.delete(delegationId);
          const current = get().delegationsById[delegationId];
          if (
            current &&
            (current.status === "accepted" ||
              current.status === "running" ||
              current.status === "needs_input")
          ) {
            set((state) => {
              const latest = state.delegationsById[delegationId];
              if (!latest) return state;
              const updated: BotDelegationRecord = {
                ...latest,
                status: "failed",
                error: reason || "Stream closed before delegation completed.",
                updatedAt: Date.now(),
              };
              const next = { ...state.delegationsById, [delegationId]: updated };
              persistStore({ ...state, delegationsById: next });
              return { delegationsById: next };
            });
          }
        },
      });
      delegationStreams.set(delegationId, handle);
    } catch {
      // Allow hostRemoteTurnStart to surface the transport error cleanly.
    }

    try {
      const ack = await hostRemoteTurnStart(input.targetDeviceId, {
        session: input.targetSessionId,
        run_id: runId,
        request_id: childRequestId,
        client_message_id: childRequestId,
        provider: input.provider,
        model: input.model,
        location: input.location,
        instructions: input.instructions,
        prompt: input.prompt,
      });

      if (!ack.accepted) {
        closeDelegationStream(delegationId);
        set((state) => {
          const latest = state.delegationsById[delegationId];
          if (!latest) return state;
          const updated: BotDelegationRecord = {
            ...latest,
            status: "failed",
            error: ack.message || "Target worker rejected delegated turn.",
            updatedAt: Date.now(),
          };
          const next = { ...state.delegationsById, [delegationId]: updated };
          persistStore({ ...state, delegationsById: next });
          return { delegationsById: next };
        });
      } else if (ack.run_id && ack.run_id !== runId) {
        set((state) => {
          const latest = state.delegationsById[delegationId];
          if (!latest) return state;
          const updated: BotDelegationRecord = {
            ...latest,
            runId: ack.run_id,
            updatedAt: Date.now(),
          };
          const next = { ...state.delegationsById, [delegationId]: updated };
          persistStore({ ...state, delegationsById: next });
          return { delegationsById: next };
        });
      }
    } catch (cause) {
      closeDelegationStream(delegationId);
      const message = cause instanceof Error ? cause.message : String(cause);
      set((state) => {
        const latest = state.delegationsById[delegationId];
        if (!latest) return state;
        const updated: BotDelegationRecord = {
          ...latest,
          status: "failed",
          error: message,
          updatedAt: Date.now(),
        };
        const next = { ...state.delegationsById, [delegationId]: updated };
        persistStore({ ...state, delegationsById: next });
        return { delegationsById: next };
      });
    }

    return get().delegationsById[delegationId] ?? initialRecord;
  },

  handleDelegationStreamEvent(delegationId, ev) {
    const current = get().delegationsById[delegationId];
    if (!current) return;
    if (
      current.status === "completed" ||
      current.status === "failed" ||
      current.status === "canceled" ||
      current.status === "offline_blocked"
    ) {
      return;
    }

    const mapped = botRunEvent(ev, current.targetSessionId, current.runId, current.botId);
    if (!mapped) return;

    set((state) => {
      const latest = state.delegationsById[delegationId];
      if (!latest) return state;
      const nextRecord: BotDelegationRecord = { ...latest, updatedAt: Date.now() };

      switch (mapped.kind) {
        case "running": {
          nextRecord.status = "running";
          break;
        }
        case "text_delta": {
          const delta = asString(mapped.payload.delta) ?? "";
          nextRecord.status = "running";
          nextRecord.output = `${latest.output}${delta}`;
          break;
        }
        case "message": {
          nextRecord.status = "running";
          nextRecord.output = asString(mapped.payload.text) ?? "";
          break;
        }
        case "approval_request": {
          const requestId = asString(mapped.payload.approval_id) ?? makeBotId("apr");
          const tool = asString(mapped.payload.tool) ?? "permission";
          const summary = asString(mapped.payload.summary) ?? "Approval required";
          const already = latest.pendingApprovals.some((a) => a.requestId === requestId);
          nextRecord.status = "needs_input";
          nextRecord.pendingApprovals = already
            ? latest.pendingApprovals
            : [...latest.pendingApprovals, { requestId, tool, summary, status: "pending" }];
          break;
        }
        case "approval_decision": {
          const requestId = asString(mapped.payload.approval_id);
          const decision = (asString(mapped.payload.decision) ??
            "allow_once") as ApprovalDecisionValue;
          nextRecord.pendingApprovals = latest.pendingApprovals.map((a) =>
            a.requestId === requestId ? { ...a, status: "decided", decision } : a,
          );
          if (nextRecord.pendingApprovals.every((a) => a.status === "decided")) {
            nextRecord.status = "running";
          }
          break;
        }
        case "completed": {
          const text = asString(mapped.payload.text);
          nextRecord.status = "completed";
          if (text) nextRecord.output = text;
          closeDelegationStream(delegationId);
          break;
        }
        case "failed": {
          nextRecord.status = "failed";
          nextRecord.error = asString(mapped.payload.error) || "Delegated run failed.";
          closeDelegationStream(delegationId);
          break;
        }
        case "canceled": {
          nextRecord.status = "canceled";
          closeDelegationStream(delegationId);
          break;
        }
        default:
          break;
      }

      const next = { ...state.delegationsById, [delegationId]: nextRecord };
      persistStore({ ...state, delegationsById: next });
      return { delegationsById: next };
    });

    const latestAfter = get().delegationsById[delegationId];
    if (latestAfter?.botHostDeviceId) {
      void hostBotDelegationEvent(latestAfter.botHostDeviceId, {
        delegation_id: delegationId,
        kind: mapped.kind,
        payload: mapped.payload,
      }).catch(() => undefined);
    }
  },

  async answerDelegationApproval(delegationId, requestId, decision, note) {
    const delegation = get().delegationsById[delegationId];
    if (!delegation) return;
    if (delegation.botHostDeviceId) {
      await hostBotDelegationAnswer(delegation.botHostDeviceId, {
        delegation_id: delegationId,
        request_id: requestId,
        decision,
        note: note?.trim() || undefined,
      });
    }
    const answer: RequestAnswer = {
      kind: "approval",
      answer: note?.trim() ? { decision, note: note.trim() } : { decision },
    };
    await hostRemoteTurnAnswer(delegation.targetDeviceId, {
      session: delegation.targetSessionId,
      request_id: requestId,
      answer,
    });

    set((state) => {
      const latest = state.delegationsById[delegationId];
      if (!latest) return state;
      const updatedApprovals = latest.pendingApprovals.map((a) =>
        a.requestId === requestId ? { ...a, status: "decided" as const, decision } : a,
      );
      const allDecided = updatedApprovals.every((a) => a.status === "decided");
      const nextStatus: BotDelegationStatus =
        decision === "deny" || decision === "deny_with_note" || decision === "cancel"
          ? "canceled"
          : allDecided
            ? "running"
            : latest.status;
      if (nextStatus === "canceled") {
        closeDelegationStream(delegationId);
      }
      const updated: BotDelegationRecord = {
        ...latest,
        pendingApprovals: updatedApprovals,
        status: nextStatus,
        updatedAt: Date.now(),
      };
      const next = { ...state.delegationsById, [delegationId]: updated };
      persistStore({ ...state, delegationsById: next });
      return { delegationsById: next };
    });
  },

  async cancelDelegation(delegationId) {
    const delegation = get().delegationsById[delegationId];
    if (!delegation) return;
    closeDelegationStream(delegationId);
    if (delegation.botHostDeviceId) {
      await hostBotDelegationCancel(delegation.botHostDeviceId, delegationId).catch(
        () => undefined,
      );
    }
    await hostStopTurn(delegation.targetDeviceId, {
      session: delegation.targetSessionId,
      run_id: delegation.runId,
    }).catch(() => undefined);

    set((state) => {
      const latest = state.delegationsById[delegationId];
      if (!latest) return state;
      const updated: BotDelegationRecord = {
        ...latest,
        status: "canceled",
        updatedAt: Date.now(),
      };
      const next = { ...state.delegationsById, [delegationId]: updated };
      persistStore({ ...state, delegationsById: next });
      return { delegationsById: next };
    });
  },

  listDelegations(botId) {
    return Object.values(get().delegationsById)
      .filter((d) => d.botId === botId)
      .sort((a, b) => b.createdAt - a.createdAt);
  },

  async saveSchedule(bot, input) {
    const { schedule } = await hostBotScheduleUpsert(bot.deviceId, {
      id: input.id,
      bot_id: bot.botId,
      name: input.name.trim(),
      prompt: input.prompt.trim(),
      cron: input.cron.trim(),
      timezone: input.timezone,
      retry_limit: input.retryLimit,
      missed_run_policy: input.missedRunPolicy,
      enabled: input.enabled,
      setup: {
        session_id: bot.sessionId,
        provider: bot.provider,
        model: bot.model || undefined,
        location: bot.locationOverride || undefined,
        instructions: bot.instructions || undefined,
      },
    });
    const record = fromDurableSchedule(schedule, bot.deviceId);
    set((state) => ({ schedulesById: { ...state.schedulesById, [record.id]: record } }));
  },

  async refreshSchedules(bot) {
    const saved = await hostBotStateGet(bot.deviceId, bot.botId);
    // Schedules left on the computer the Bot moved from come along to the new one.
    const moved = get()
      .listSchedules(bot.botId)
      .filter((s) => s.botHostDeviceId && s.botHostDeviceId !== bot.deviceId);
    const here = (saved.schedules ?? []).map((raw) => fromDurableSchedule(raw, bot.deviceId));
    for (const schedule of here) await get().saveSchedule(bot, schedule);
    for (const schedule of moved) {
      // Off the old computer first, so two computers never run the same schedule.
      await hostBotScheduleDelete(schedule.botHostDeviceId!, schedule.id).catch(() => {
        throw new Error(
          `"${schedule.name}" is still scheduled on this Bot's old computer. It moves here once that computer is online.`,
        );
      });
      await get().saveSchedule(bot, schedule);
    }
  },

  async setScheduleEnabled(scheduleId, enabled) {
    const host = get().schedulesById[scheduleId]?.botHostDeviceId;
    if (!host) return;
    const { schedule } = await hostBotScheduleSetEnabled(host, scheduleId, enabled);
    const record = fromDurableSchedule(schedule, host);
    set((state) => ({ schedulesById: { ...state.schedulesById, [scheduleId]: record } }));
  },

  async deleteSchedule(scheduleId) {
    const host = get().schedulesById[scheduleId]?.botHostDeviceId;
    if (host) await hostBotScheduleDelete(host, scheduleId);
    set((state) => {
      const next = { ...state.schedulesById };
      delete next[scheduleId];
      return { schedulesById: next };
    });
  },

  async runScheduleNow(scheduleId) {
    const schedule = get().schedulesById[scheduleId];
    if (!schedule?.botHostDeviceId) return;
    const { run } = await hostBotScheduleRun(schedule.botHostDeviceId, scheduleId);
    get().showScheduledRuns(schedule.botId, [run]);
  },

  showScheduledRuns(botId, runs) {
    const bot = useBotsStore.getState().botsById[botId];
    if (!bot || runs.length === 0) return;
    set((state) => {
      const current = state.threadsByBotId[botId] ?? { botId, runs: [], activeRunId: null };
      return withThread(state, withScheduledRuns(current, runs, bot));
    });
  },

  listSchedules(botId) {
    return Object.values(get().schedulesById)
      .filter((s) => s.botId === botId)
      .sort((a, b) => b.createdAt - a.createdAt);
  },
}));
