import { create } from "zustand";
import { sessionsPersistencePort } from "./persistence_port";
import {
  classifySessionStatus,
  inferBindingKind,
  isAgentRuntimeSession,
  type AgentSession,
  type RawLiveTerminalSession,
  type RuntimeBinding,
  type UnifiedSessionStatus,
} from "./types";

interface SessionRegistryState {
  account: string;
  sessionsById: Record<string, AgentSession>;
  hydrated: boolean;
  hydrate: (account: string) => Promise<void>;
  upsertSession: (
    session: Omit<AgentSession, "bindings" | "ownerLeaseEpoch" | "archived" | "createdAt" | "lastActivityAt"> & {
      bindings?: RuntimeBinding[];
      ownerLeaseEpoch?: number;
      archived?: boolean;
      createdAt?: number;
      lastActivityAt?: number;
    },
  ) => AgentSession;
  bindRuntime: (sessionId: string, binding: RuntimeBinding) => void;
  updateStatus: (sessionId: string, status: UnifiedSessionStatus, statusDetail?: string) => void;
  switchSessionDevice: (sessionId: string, targetDeviceId: string, targetDeviceName?: string) => boolean;
  reconcileLiveTerminals: (
    workspaceId: string,
    workspaceName: string,
    checkoutId: string,
    liveTerminals: readonly RawLiveTerminalSession[],
  ) => void;
  archiveSession: (sessionId: string) => void;
  listAgentSessions: (filter?: { workspaceId?: string; includeArchived?: boolean }) => AgentSession[];
  findByRuntimeId: (runtimeId: string) => AgentSession | undefined;
}

function makeCommandId(prefix: string): string {
  return `${prefix}_${Date.now()}_${Math.random().toString(36).slice(2, 10)}`;
}

export function createLogicalSessionId(): string {
  const rand =
    typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
      ? crypto.randomUUID().replace(/-/g, "").slice(0, 16)
      : `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 10)}`;
  return `sess_${rand}`;
}

export const useSessionRegistry = create<SessionRegistryState>((set, get) => ({
  account: "",
  sessionsById: {},
  hydrated: false,

  async hydrate(account) {
    set({ account });
    const persistence = sessionsPersistencePort.maybe();
    if (!persistence || !account) {
      set({ hydrated: true });
      return;
    }
    try {
      const rows = await persistence.list(account);
      const merged: Record<string, AgentSession> = { ...get().sessionsById };
      for (const row of rows) {
        if (!row?.sessionId) continue;
        merged[row.sessionId] = {
          ...row,
          status: classifySessionStatus(row.status),
          bindings: Array.isArray(row.bindings) ? row.bindings : [],
        };
      }
      set({ sessionsById: merged, hydrated: true });
    } catch {
      set({ hydrated: true });
    }
  },

  upsertSession(input) {
    const now = Date.now();
    const existing = get().sessionsById[input.sessionId];
    const next: AgentSession = {
      ...existing,
      ...input,
      status: classifySessionStatus(input.status),
      ownerLeaseEpoch: input.ownerLeaseEpoch ?? existing?.ownerLeaseEpoch ?? 1,
      archived: input.archived ?? existing?.archived ?? false,
      createdAt: input.createdAt ?? existing?.createdAt ?? now,
      lastActivityAt: input.lastActivityAt ?? now,
      bindings: input.bindings ?? existing?.bindings ?? [],
    };
    set((state) => ({
      sessionsById: { ...state.sessionsById, [next.sessionId]: next },
    }));
    const persistence = sessionsPersistencePort.maybe();
    if (persistence && next.account) {
      void persistence.upsert(next.account, makeCommandId("sess_upsert"), next).catch(() => {});
    }
    return next;
  },

  bindRuntime(sessionId, binding) {
    const existing = get().sessionsById[sessionId];
    if (!existing) return;
    const filtered = existing.bindings.filter((b) => b.bindingId !== binding.bindingId);
    const next: AgentSession = {
      ...existing,
      bindings: [...filtered, binding],
      lastActivityAt: Date.now(),
    };
    set((state) => ({
      sessionsById: { ...state.sessionsById, [sessionId]: next },
    }));
    const persistence = sessionsPersistencePort.maybe();
    if (persistence && existing.account) {
      void persistence.bindRuntime(existing.account, makeCommandId("sess_bind"), binding).catch(() => {});
    }
  },

  updateStatus(sessionId, status, statusDetail) {
    const existing = get().sessionsById[sessionId];
    if (!existing) return;
    const classified = classifySessionStatus(status);
    const detail = statusDetail ?? existing.statusDetail;
    if (existing.status === classified && existing.statusDetail === detail) return;
    const next: AgentSession = {
      ...existing,
      status: classified,
      statusDetail: detail,
      lastActivityAt: Date.now(),
    };
    set((state) => ({
      sessionsById: { ...state.sessionsById, [sessionId]: next },
    }));
    const persistence = sessionsPersistencePort.maybe();
    if (persistence && existing.account) {
      void persistence
        .updateStatus(existing.account, makeCommandId("sess_status"), sessionId, classified, detail)
        .catch(() => {});
    }
  },

  switchSessionDevice(sessionId, targetDeviceId, targetDeviceName) {
    const existing = get().sessionsById[sessionId];
    if (!existing || !targetDeviceId.trim()) return false;
    if (existing.activeDeviceId === targetDeviceId) return true;
    const nextEpoch = existing.ownerLeaseEpoch + 1;
    const next: AgentSession = {
      ...existing,
      activeDeviceId: targetDeviceId,
      ...(targetDeviceName ? { activeDeviceName: targetDeviceName } : {}),
      ownerLeaseEpoch: nextEpoch,
      lastActivityAt: Date.now(),
    };
    set((state) => ({
      sessionsById: { ...state.sessionsById, [sessionId]: next },
    }));
    const persistence = sessionsPersistencePort.maybe();
    if (persistence && existing.account) {
      void persistence
        .switchDevice(
          existing.account,
          makeCommandId("sess_switch"),
          sessionId,
          targetDeviceId,
          existing.ownerLeaseEpoch,
        )
        .catch(() => {});
    }
    return true;
  },

  reconcileLiveTerminals(workspaceId, workspaceName, checkoutId, liveTerminals) {
    const account = get().account || "local";
    const byId = { ...get().sessionsById };
    let changed = false;

    for (const raw of liveTerminals) {
      // Strictly exclude ordinary shell terminals!
      if (!isAgentRuntimeSession(raw)) continue;

      const existing =
        (raw.sessionId && byId[raw.sessionId]) ||
        Object.values(byId).find((s) =>
          s.bindings.some((b) => b.ptyId === raw.id || b.bindingId === raw.id),
        );

      const sessionId = existing?.sessionId ?? raw.sessionId ?? `sess_pty_${raw.id}`;
      const status = classifySessionStatus(raw.state);
      const agentName =
        raw.customLabel?.trim() ||
        raw.agent?.trim() ||
        existing?.agentName ||
        raw.title?.trim() ||
        "Agent";
      const provider = (raw.agent ?? existing?.provider ?? "").toLowerCase();
      const binding: RuntimeBinding = {
        bindingId: raw.id,
        sessionId,
        deviceId: raw.deviceId ?? existing?.activeDeviceId ?? "local",
        kind: inferBindingKind(raw.id),
        ptyId: raw.id,
        alive: true,
        updatedAt: Date.now(),
      };

      const prevBindings = (existing?.bindings ?? []).filter((b) => b.bindingId !== binding.bindingId);
      const next: AgentSession = {
        sessionId,
        account: existing?.account ?? account,
        workspaceId: existing?.workspaceId ?? workspaceId,
        workspaceName: existing?.workspaceName ?? workspaceName,
        checkoutId: existing?.checkoutId ?? checkoutId,
        checkoutLabel: existing?.checkoutLabel ?? checkoutId,
        activeDeviceId: existing?.activeDeviceId ?? raw.deviceId ?? "local",
        activeDeviceName: existing?.activeDeviceName ?? raw.deviceName ?? "Local",
        ownerLeaseEpoch: existing?.ownerLeaseEpoch ?? 1,
        agentName,
        provider,
        model: existing?.model ?? "",
        status,
        statusDetail: raw.title?.trim() || existing?.statusDetail || "",
        linkedTaskId: existing?.linkedTaskId ?? null,
        linkedSpaceId: existing?.linkedSpaceId ?? null,
        linkedTaskKey: existing?.linkedTaskKey ?? null,
        archived: false,
        createdAt: existing?.createdAt ?? Date.now(),
        lastActivityAt: Date.now(),
        bindings: [...prevBindings, binding],
      };

      if (
        !existing ||
        existing.status !== next.status ||
        existing.agentName !== next.agentName ||
        existing.bindings.length !== next.bindings.length
      ) {
        byId[sessionId] = next;
        changed = true;
      }
    }

    if (changed) {
      set({ sessionsById: byId });
    }
  },

  archiveSession(sessionId) {
    const existing = get().sessionsById[sessionId];
    if (!existing) return;
    set((state) => ({
      sessionsById: {
        ...state.sessionsById,
        [sessionId]: { ...existing, archived: true, lastActivityAt: Date.now() },
      },
    }));
    const persistence = sessionsPersistencePort.maybe();
    if (persistence && existing.account) {
      void persistence.archive(existing.account, makeCommandId("sess_archive"), sessionId).catch(() => {});
    }
  },

  listAgentSessions(filter) {
    const includeArchived = filter?.includeArchived ?? false;
    return Object.values(get().sessionsById)
      .filter((s) => {
        if (!includeArchived && s.archived) return false;
        if (filter?.workspaceId && s.workspaceId !== filter.workspaceId) return false;
        return true;
      })
      .sort((a, b) => b.lastActivityAt - a.lastActivityAt);
  },

  findByRuntimeId(runtimeId) {
    return Object.values(get().sessionsById).find(
      (s) =>
        s.sessionId === runtimeId ||
        s.bindings.some(
          (b) =>
            b.bindingId === runtimeId ||
            b.ptyId === runtimeId ||
            b.nativeSessionId === runtimeId,
        ),
    );
  },
}));
