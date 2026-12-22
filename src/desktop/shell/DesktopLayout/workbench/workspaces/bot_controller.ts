import { create } from "zustand";
import {
  computerDevicesOf,
  useHostsStore,
  type HostStreamEvent,
  type HostStreamHandle,
  type HostSubscribeInitial,
} from "@/features/account/devices/remote_control";
import {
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
  type HostDurableBotDelegation,
  type HostDurableBotSchedule,
  type HostScheduledRun,
  type ScheduledRunOutcome,
  type RequestAnswer,
} from "@/features/account/devices/host_transport";
import type { StructuredRunDescriptor } from "@/features/agents/conversations/view/structured_transcript_adapter";
import {
  useBotsStore,
  useSessionRegistry,
  type AgentSession,
  type BotRecord,
  type UnifiedSessionStatus,
} from "@/features/sessions";
import {
  botRunEvent,
  withEvent,
  withRun,
  withScheduledRuns,
  type BotThreadRun,
  type BotThreadState,
} from "@/features/sessions/bot_runs";

const STORAGE_KEY = "misty.bot-controller.v1";

export type BotDelegationStatus =
  "accepted" | "running" | "needs_input" | "completed" | "failed" | "canceled" | "offline_blocked";

export interface BotDelegationApproval {
  requestId: string;
  tool: string;
  summary: string;
  status: "pending" | "decided";
  decision?: ApprovalDecisionValue;
}

export interface BotDelegationRecord {
  delegationId: string;
  botId: string;
  botHostDeviceId?: string;
  parentRequestId: string;
  childRequestId: string;
  runId: string;
  targetDeviceId: string;
  targetDeviceName: string;
  targetWorkspaceId: string;
  targetWorkspaceName: string;
  targetSessionId: string;
  provider: string;
  model?: string;
  location?: string;
  prompt: string;
  status: BotDelegationStatus;
  output: string;
  error?: string;
  pendingApprovals: BotDelegationApproval[];
  needsReview?: boolean;
  createdAt: number;
  updatedAt: number;
}

export type ScheduleMissedRunPolicy = "skip" | "run_once" | "catch_up";

export interface BotScheduleRecord {
  id: string;
  botId: string;
  botHostDeviceId?: string;
  name: string;
  prompt: string;
  cron: string;
  timezone: string;
  retryLimit: number;
  missedRunPolicy: ScheduleMissedRunPolicy;
  enabled: boolean;
  lastRunAt?: number;
  lastOutcome?: ScheduledRunOutcome;
  lastError?: string;
  createdAt: number;
  updatedAt: number;
}

export type BotScheduleInput = Pick<
  BotScheduleRecord,
  "name" | "prompt" | "cron" | "timezone" | "retryLimit" | "missedRunPolicy" | "enabled"
> & { id?: string };

export interface SyncedWorkspaceRef {
  workspaceId: string;
  name: string;
  deviceId: string;
  deviceName?: string;
  folder?: string;
}

export interface BotCatalogWorkspace {
  workspaceId: string;
  name: string;
  deviceId: string;
  deviceName: string;
  folder?: string;
  label: string;
}

export interface BotCatalogDevice {
  deviceId: string;
  name: string;
  online: boolean;
  remoteControl: boolean;
  shellOnly: boolean;
}

export interface BotCatalogSession {
  sessionId: string;
  workspaceId: string;
  workspaceName: string;
  deviceId: string;
  deviceName: string;
  agentName: string;
  provider: string;
  status: UnifiedSessionStatus;
  shellOnly: boolean;
}

export interface BotAuthorizedCatalog {
  workspaces: BotCatalogWorkspace[];
  devices: BotCatalogDevice[];
  sessions: BotCatalogSession[];
  memorySummary: {
    turnCount: number;
    delegationCount: number;
    activeScheduleCount: number;
  };
}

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

interface PersistedBotControllerSnapshot {
  threadsByBotId: Record<string, BotThreadState>;
  delegationsById: Record<string, BotDelegationRecord>;
  schedulesById: Record<string, BotScheduleRecord>;
}

function fromDurableDelegation(
  raw: HostDurableBotDelegation,
  botHostDeviceId: string,
): BotDelegationRecord {
  return {
    delegationId: raw.delegation_id,
    botId: raw.bot_id,
    botHostDeviceId,
    parentRequestId: raw.parent_request_id,
    childRequestId: raw.child_request_id,
    runId: raw.run_id,
    targetDeviceId: raw.target_device_id,
    targetDeviceName: raw.target_device_name,
    targetWorkspaceId: raw.target_workspace_id,
    targetWorkspaceName: raw.target_workspace_name,
    targetSessionId: raw.target_session_id,
    provider: raw.provider,
    model: raw.model,
    location: raw.location,
    prompt: raw.prompt,
    status: raw.status,
    output: raw.output,
    error: raw.error,
    pendingApprovals: (raw.pending_approvals ?? []).map((a) => ({
      requestId: a.request_id,
      tool: a.tool,
      summary: a.summary,
      status: a.status,
      decision: a.decision,
    })),
    needsReview: raw.needs_review,
    createdAt: raw.created_at_ms,
    updatedAt: raw.updated_at_ms,
  };
}

function fromDurableSchedule(
  raw: HostDurableBotSchedule,
  botHostDeviceId: string,
): BotScheduleRecord {
  return {
    id: raw.id,
    botId: raw.bot_id,
    botHostDeviceId,
    name: raw.name,
    prompt: raw.prompt,
    cron: raw.cron,
    timezone: raw.timezone,
    retryLimit: raw.retry_limit,
    missedRunPolicy: raw.missed_run_policy,
    enabled: raw.enabled,
    lastRunAt: raw.last_run_at_ms,
    lastOutcome: raw.last_outcome,
    lastError: raw.last_error,
    createdAt: raw.created_at_ms,
    updatedAt: raw.updated_at_ms,
  };
}

const delegationStreams = new Map<string, HostStreamHandle<HostSubscribeInitial>>();

function makeId(prefix: string): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return `${prefix}_${crypto.randomUUID().replace(/-/g, "").slice(0, 16)}`;
  }
  return `${prefix}_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 10)}`;
}

// Local cache only for client thread UI recovery when offline; authoritative
// schedule, delegation, and approval state lives on dedicated Bot host C.
function readPersistedSnapshot(): PersistedBotControllerSnapshot {
  try {
    if (typeof localStorage === "undefined") {
      return { threadsByBotId: {}, delegationsById: {}, schedulesById: {} };
    }
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return { threadsByBotId: {}, delegationsById: {}, schedulesById: {} };
    const parsed = JSON.parse(raw) as Partial<PersistedBotControllerSnapshot>;
    return {
      threadsByBotId:
        parsed.threadsByBotId && typeof parsed.threadsByBotId === "object"
          ? parsed.threadsByBotId
          : {},
      delegationsById:
        parsed.delegationsById && typeof parsed.delegationsById === "object"
          ? parsed.delegationsById
          : {},
      schedulesById:
        parsed.schedulesById && typeof parsed.schedulesById === "object"
          ? parsed.schedulesById
          : {},
    };
  } catch {
    return { threadsByBotId: {}, delegationsById: {}, schedulesById: {} };
  }
}

function writePersistedSnapshot(snapshot: PersistedBotControllerSnapshot): void {
  try {
    if (typeof localStorage === "undefined") return;
    localStorage.setItem(STORAGE_KEY, JSON.stringify(snapshot));
  } catch {
    // Ignore storage quota / private mode failures.
  }
}

function asRecord(value: unknown): Record<string, unknown> | null {
  return value && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : null;
}

function asString(value: unknown): string | undefined {
  return typeof value === "string" ? value : undefined;
}

/**
 * Account-wide authorized catalog discovery for a Bot.
 * - Preserves distinct IDs for same-named workspaces across different devices
 *   (e.g. `"Orbit"` on Device A vs `"Orbit"` on Device B).
 * - Resolves online remote computers (`computerDevicesOf(hosts)`).
 * - Resolves active agent sessions (`useSessionRegistry`).
 * - Labels shell-only targets separately so Bots never confuse raw SSH/PTY shells
 *   with structured agent workspaces.
 */
export function discoverBotCatalog(input: {
  account: string;
  botId?: string;
  hosts?: ReturnType<typeof useHostsStore.getState>["devices"];
  sessions?: AgentSession[];
  syncedWorkspaces?: readonly SyncedWorkspaceRef[];
}): BotAuthorizedCatalog {
  const hosts = input.hosts ?? useHostsStore.getState().devices;
  const computers = computerDevicesOf(hosts);
  const deviceNameById = new Map<string, string>();
  const devices: BotCatalogDevice[] = computers.map((host) => {
    const name = host.name?.trim() || host.id;
    deviceNameById.set(host.id, name);
    return {
      deviceId: host.id,
      name,
      online: Boolean(host.online),
      remoteControl: Boolean(host.remote_control),
      shellOnly: false,
    };
  });

  const rawSessions =
    input.sessions ??
    Object.values(useSessionRegistry.getState().sessionsById).filter(
      (s) => !s.archived && (!input.account || s.account === input.account),
    );

  const sessions: BotCatalogSession[] = rawSessions
    .filter((s) => !s.archived)
    .map((s) => {
      const isShellOnly =
        s.bindings.length > 0 && s.bindings.every((b) => b.kind === "terminal_pty") && !s.provider;
      return {
        sessionId: s.sessionId,
        workspaceId: s.workspaceId,
        workspaceName: s.workspaceName,
        deviceId: s.activeDeviceId,
        deviceName: s.activeDeviceName || deviceNameById.get(s.activeDeviceId) || s.activeDeviceId,
        agentName: s.agentName,
        provider: s.provider,
        status: s.status,
        shellOnly: isShellOnly,
      };
    });

  // Preserve distinct `(workspaceId, deviceId)` entries; never collapse same-named workspaces!
  const workspaceMap = new Map<string, BotCatalogWorkspace>();
  for (const ws of input.syncedWorkspaces ?? []) {
    const key = `${ws.deviceId}::${ws.workspaceId}`;
    const deviceName = ws.deviceName?.trim() || deviceNameById.get(ws.deviceId) || ws.deviceId;
    workspaceMap.set(key, {
      workspaceId: ws.workspaceId,
      name: ws.name,
      deviceId: ws.deviceId,
      deviceName,
      folder: ws.folder,
      label: `${ws.name} (${deviceName})`,
    });
  }
  for (const sess of sessions) {
    if (sess.workspaceId.startsWith("bot:")) continue;
    const key = `${sess.deviceId}::${sess.workspaceId}`;
    if (!workspaceMap.has(key)) {
      workspaceMap.set(key, {
        workspaceId: sess.workspaceId,
        name: sess.workspaceName,
        deviceId: sess.deviceId,
        deviceName: sess.deviceName,
        label: `${sess.workspaceName} (${sess.deviceName})`,
      });
    }
  }

  const controllerState = useBotControllerStore.getState();
  const turnCount = input.botId
    ? (controllerState.threadsByBotId[input.botId]?.runs.length ?? 0)
    : 0;
  const delegationCount = input.botId
    ? Object.values(controllerState.delegationsById).filter((d) => d.botId === input.botId).length
    : Object.keys(controllerState.delegationsById).length;
  const activeScheduleCount = input.botId
    ? Object.values(controllerState.schedulesById).filter(
        (s) => s.botId === input.botId && s.enabled,
      ).length
    : Object.values(controllerState.schedulesById).filter((s) => s.enabled).length;

  return {
    workspaces: [...workspaceMap.values()],
    devices,
    sessions,
    memorySummary: {
      turnCount,
      delegationCount,
      activeScheduleCount,
    },
  };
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
    const delegationId = makeId("dlg");
    const runId = makeId("drun");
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
      let nextRecord: BotDelegationRecord = { ...latest, updatedAt: Date.now() };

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
          const requestId = asString(mapped.payload.approval_id) ?? makeId("apr");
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
