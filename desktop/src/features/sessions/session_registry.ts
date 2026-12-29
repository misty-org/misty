import { create } from "zustand";
import { sessionsPersistencePort } from "./persistence_port";
import {
  classifySessionStatus,
  inferBindingKind,
  isOwnTerminal,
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
    session: Omit<
      AgentSession,
      "bindings" | "ownerLeaseEpoch" | "archived" | "createdAt" | "lastActivityAt"
    > & {
      bindings?: RuntimeBinding[];
      ownerLeaseEpoch?: number;
      archived?: boolean;
      createdAt?: number;
      lastActivityAt?: number;
    },
  ) => AgentSession;
  updateStatus: (sessionId: string, status: UnifiedSessionStatus, statusDetail?: string) => void;
  switchSessionDevice: (
    sessionId: string,
    targetDeviceId: string,
    targetDeviceName?: string,
  ) => boolean;
  reconcileLiveTerminals: (liveTerminals: readonly RawLiveTerminalSession[]) => void;
  archiveSession: (sessionId: string) => void;
  listAgentSessions: (filter?: {
    workspaceId?: string;
    includeArchived?: boolean;
  }) => AgentSession[];
  findByRuntimeId: (runtimeId: string) => AgentSession | undefined;
}

export function createLogicalSessionId(): string {
  const rand =
    typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
      ? crypto.randomUUID().replace(/-/g, "").slice(0, 16)
      : `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 10)}`;
  return `sess_${rand}`;
}

/** The chat an older Misty held with the agent in a terminal it started. */
const chatBehind = (terminal: string) => `sess_pty_${terminal}`;

/** The person's chats with agents. An agent in a terminal without a chat is listed from the terminal. */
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
      const merged: Record<string, AgentSession> = Object.fromEntries(
        Object.entries(get().sessionsById).filter(([, row]) => row.account === account),
      );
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
      void persistence.upsert(next.account, next).catch(() => {});
    }
    return next;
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
        .updateStatus(existing.account, sessionId, classified, detail)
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
        .switchDevice(existing.account, sessionId, targetDeviceId, existing.ownerLeaseEpoch)
        .catch(() => {});
    }
    return true;
  },

  reconcileLiveTerminals(liveTerminals) {
    const byId = { ...get().sessionsById };
    let changed = false;
    for (const raw of liveTerminals) {
      const chat = isOwnTerminal(raw.id) ? undefined : get().findByRuntimeId(raw.id);
      if (!chat) continue;
      const status = classifySessionStatus(raw.state);
      if (chat.status === status && chat.bindings.some((b) => b.bindingId === raw.id)) continue;
      const binding: RuntimeBinding = {
        bindingId: raw.id,
        sessionId: chat.sessionId,
        deviceId: chat.activeDeviceId,
        kind: inferBindingKind(raw.id),
        ptyId: raw.id,
        alive: true,
        updatedAt: Date.now(),
      };
      byId[chat.sessionId] = {
        ...chat,
        status,
        statusDetail: raw.title?.trim() || chat.statusDetail,
        lastActivityAt: Date.now(),
        bindings: [...chat.bindings.filter((b) => b.bindingId !== raw.id), binding],
      };
      changed = true;
    }
    if (changed) set({ sessionsById: byId });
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
        s.sessionId === chatBehind(runtimeId) ||
        s.bindings.some(
          (b) =>
            b.bindingId === runtimeId || b.ptyId === runtimeId || b.nativeSessionId === runtimeId,
        ),
    );
  },
}));
