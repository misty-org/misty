import { create } from "zustand";
import {
  deleteConversationSession,
  deleteWorkspaceThread,
  listWorkspaceThreads,
  syncConversationSession,
  upsertWorkspaceThread,
  type OwnerWorkspaceThread,
} from "./workspace_threads_api";

export interface WorkspaceThread {
  id: string;
  workspaceId: string;
  name: string;
  gitBranch?: string;
  worktreePath?: string;
  isDefault: boolean;
  revision: number;
  archivedAt?: string;
  createdAt: string;
  updatedAt: string;
}

function fromApi(row: OwnerWorkspaceThread): WorkspaceThread {
  return {
    id: row.id,
    workspaceId: row.workspace_id,
    name: row.name,
    gitBranch: row.git_branch,
    worktreePath: row.worktree_path,
    isDefault: row.is_default,
    revision: row.revision,
    archivedAt: row.archived_at,
    createdAt: row.created_at,
    updatedAt: row.updated_at,
  };
}

function defaultThreadFor(workspaceId: string): WorkspaceThread {
  const now = new Date().toISOString();
  return {
    id: `thr_default_${workspaceId}`,
    workspaceId,
    name: "General",
    isDefault: true,
    revision: 0,
    createdAt: now,
    updatedAt: now,
  };
}

function makeThreadId(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return `thr_${crypto.randomUUID().replace(/-/g, "").slice(0, 16)}`;
  }
  return `thr_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 8)}`;
}

interface WorkspaceThreadsState {
  threadsByWorkspace: Record<string, WorkspaceThread[]>;
  activeThreadByWorkspace: Record<string, string>;
  /** Open conversation tab IDs per Thread. Closing a tab removes it ONLY here. */
  openTabsByThread: Record<string, string[]>;
  /** Maps a conversation/session ID to its owning Thread ID. */
  threadBySession: Record<string, string>;
  loadedWorkspaces: Record<string, boolean>;

  loadThreads: (workspaceId: string) => Promise<WorkspaceThread[]>;
  ensureDefaultThread: (workspaceId: string) => WorkspaceThread;
  setActiveThread: (workspaceId: string, threadId: string) => void;
  createThread: (
    workspaceId: string,
    input: { name: string; gitBranch?: string; worktreePath?: string },
  ) => Promise<WorkspaceThread>;
  renameThread: (workspaceId: string, threadId: string, name: string) => Promise<WorkspaceThread>;
  archiveThread: (workspaceId: string, threadId: string) => Promise<void>;
  deleteThread: (workspaceId: string, threadId: string) => Promise<void>;

  assignSessionToThread: (sessionId: string, threadId: string) => void;
  openTab: (threadId: string, sessionId: string) => void;
  /** Closing a tab only hides it from the tab bar; the conversation stays alive. */
  closeTab: (threadId: string, sessionId: string) => void;

  renameConversation: (
    sessionId: string,
    input: {
      workspaceId: string;
      threadId?: string;
      deviceId: string;
      engineId: string;
      title: string;
    },
  ) => Promise<void>;
  archiveConversation: (
    sessionId: string,
    input: {
      workspaceId: string;
      threadId?: string;
      deviceId: string;
      engineId: string;
      title: string;
    },
  ) => Promise<void>;
  deleteConversation: (sessionId: string, threadId?: string) => Promise<void>;
}

export const useWorkspaceThreadsStore = create<WorkspaceThreadsState>((set, get) => ({
  threadsByWorkspace: {},
  activeThreadByWorkspace: {},
  openTabsByThread: {},
  threadBySession: {},
  loadedWorkspaces: {},

  ensureDefaultThread(workspaceId) {
    const existing = get().threadsByWorkspace[workspaceId];
    if (existing && existing.length > 0) {
      return existing.find((t) => t.isDefault) ?? existing[0]!;
    }
    const def = defaultThreadFor(workspaceId);
    set((state) => ({
      threadsByWorkspace: { ...state.threadsByWorkspace, [workspaceId]: [def] },
      activeThreadByWorkspace: {
        ...state.activeThreadByWorkspace,
        [workspaceId]: state.activeThreadByWorkspace[workspaceId] ?? def.id,
      },
    }));
    return def;
  },

  async loadThreads(workspaceId) {
    try {
      const rows = await listWorkspaceThreads(workspaceId, false);
      const threads = rows.map(fromApi);
      const active =
        get().activeThreadByWorkspace[workspaceId] ??
        threads.find((t) => t.isDefault)?.id ??
        threads[0]?.id ??
        "";
      set((state) => ({
        threadsByWorkspace: { ...state.threadsByWorkspace, [workspaceId]: threads },
        activeThreadByWorkspace: active
          ? { ...state.activeThreadByWorkspace, [workspaceId]: active }
          : state.activeThreadByWorkspace,
        loadedWorkspaces: { ...state.loadedWorkspaces, [workspaceId]: true },
      }));
      return threads;
    } catch {
      const def = get().ensureDefaultThread(workspaceId);
      set((state) => ({
        loadedWorkspaces: { ...state.loadedWorkspaces, [workspaceId]: true },
      }));
      return [def];
    }
  },

  setActiveThread(workspaceId, threadId) {
    set((state) => ({
      activeThreadByWorkspace: { ...state.activeThreadByWorkspace, [workspaceId]: threadId },
    }));
  },

  async createThread(workspaceId, input) {
    const trimmed = input.name.trim();
    if (!trimmed) throw new Error("Enter a unique thread name.");
    const current = get().threadsByWorkspace[workspaceId] ?? [];
    if (current.some((t) => !t.archivedAt && t.name.toLowerCase() === trimmed.toLowerCase())) {
      throw new Error(`A thread named "${trimmed}" already exists in this workspace.`);
    }
    const id = makeThreadId();
    const saved = await upsertWorkspaceThread(workspaceId, {
      id,
      name: trimmed,
      gitBranch: input.gitBranch,
      worktreePath: input.worktreePath,
      expectedRevision: 0,
    });
    const thread = fromApi(saved);
    set((state) => ({
      threadsByWorkspace: {
        ...state.threadsByWorkspace,
        [workspaceId]: [...(state.threadsByWorkspace[workspaceId] ?? []), thread],
      },
      activeThreadByWorkspace: { ...state.activeThreadByWorkspace, [workspaceId]: thread.id },
    }));
    return thread;
  },

  async renameThread(workspaceId, threadId, name) {
    const trimmed = name.trim();
    if (!trimmed) throw new Error("Enter a unique thread name.");
    const list = get().threadsByWorkspace[workspaceId] ?? [];
    const target = list.find((t) => t.id === threadId);
    if (!target) throw new Error("Thread not found.");
    if (
      list.some(
        (t) => t.id !== threadId && !t.archivedAt && t.name.toLowerCase() === trimmed.toLowerCase(),
      )
    ) {
      throw new Error(`A thread named "${trimmed}" already exists in this workspace.`);
    }
    const saved = await upsertWorkspaceThread(workspaceId, {
      id: target.id,
      name: trimmed,
      gitBranch: target.gitBranch,
      worktreePath: target.worktreePath,
      isDefault: target.isDefault,
      expectedRevision: target.revision,
    });
    const updated = fromApi(saved);
    set((state) => ({
      threadsByWorkspace: {
        ...state.threadsByWorkspace,
        [workspaceId]: (state.threadsByWorkspace[workspaceId] ?? []).map((t) =>
          t.id === threadId ? updated : t,
        ),
      },
    }));
    return updated;
  },

  async archiveThread(workspaceId, threadId) {
    const list = get().threadsByWorkspace[workspaceId] ?? [];
    const target = list.find((t) => t.id === threadId);
    if (!target) return;
    await upsertWorkspaceThread(workspaceId, {
      id: target.id,
      name: target.name,
      gitBranch: target.gitBranch,
      worktreePath: target.worktreePath,
      isDefault: target.isDefault,
      archived: true,
      expectedRevision: target.revision,
    });
    set((state) => {
      const remaining = (state.threadsByWorkspace[workspaceId] ?? []).filter(
        (t) => t.id !== threadId,
      );
      const nextActive =
        state.activeThreadByWorkspace[workspaceId] === threadId
          ? (remaining[0]?.id ?? "")
          : (state.activeThreadByWorkspace[workspaceId] ?? "");
      return {
        threadsByWorkspace: { ...state.threadsByWorkspace, [workspaceId]: remaining },
        activeThreadByWorkspace: nextActive
          ? { ...state.activeThreadByWorkspace, [workspaceId]: nextActive }
          : state.activeThreadByWorkspace,
      };
    });
  },

  async deleteThread(workspaceId, threadId) {
    await deleteWorkspaceThread(workspaceId, threadId);
    set((state) => {
      const remaining = (state.threadsByWorkspace[workspaceId] ?? []).filter(
        (t) => t.id !== threadId,
      );
      const nextActive =
        state.activeThreadByWorkspace[workspaceId] === threadId
          ? (remaining[0]?.id ?? "")
          : (state.activeThreadByWorkspace[workspaceId] ?? "");
      const nextTabs = { ...state.openTabsByThread };
      delete nextTabs[threadId];
      return {
        threadsByWorkspace: { ...state.threadsByWorkspace, [workspaceId]: remaining },
        activeThreadByWorkspace: nextActive
          ? { ...state.activeThreadByWorkspace, [workspaceId]: nextActive }
          : state.activeThreadByWorkspace,
        openTabsByThread: nextTabs,
      };
    });
  },

  assignSessionToThread(sessionId, threadId) {
    set((state) => {
      const tabs = state.openTabsByThread[threadId] ?? [];
      return {
        threadBySession: { ...state.threadBySession, [sessionId]: threadId },
        openTabsByThread: tabs.includes(sessionId)
          ? state.openTabsByThread
          : { ...state.openTabsByThread, [threadId]: [...tabs, sessionId] },
      };
    });
  },

  openTab(threadId, sessionId) {
    set((state) => {
      const tabs = state.openTabsByThread[threadId] ?? [];
      if (tabs.includes(sessionId)) return state;
      return {
        threadBySession: { ...state.threadBySession, [sessionId]: threadId },
        openTabsByThread: { ...state.openTabsByThread, [threadId]: [...tabs, sessionId] },
      };
    });
  },

  closeTab(threadId, sessionId) {
    set((state) => {
      const tabs = state.openTabsByThread[threadId] ?? [];
      if (!tabs.includes(sessionId)) return state;
      return {
        openTabsByThread: {
          ...state.openTabsByThread,
          [threadId]: tabs.filter((id) => id !== sessionId),
        },
      };
    });
  },

  async renameConversation(sessionId, input) {
    await syncConversationSession({
      id: sessionId,
      workspaceId: input.workspaceId,
      threadId: input.threadId ?? get().threadBySession[sessionId],
      deviceId: input.deviceId,
      engineId: input.engineId,
      title: input.title.trim(),
    });
  },

  async archiveConversation(sessionId, input) {
    await syncConversationSession({
      id: sessionId,
      workspaceId: input.workspaceId,
      threadId: input.threadId ?? get().threadBySession[sessionId],
      deviceId: input.deviceId,
      engineId: input.engineId,
      title: input.title,
      archived: true,
    });
    const thrId = input.threadId ?? get().threadBySession[sessionId];
    if (thrId) get().closeTab(thrId, sessionId);
  },

  async deleteConversation(sessionId, threadId) {
    await deleteConversationSession(sessionId);
    const thrId = threadId ?? get().threadBySession[sessionId];
    set((state) => {
      const nextBySession = { ...state.threadBySession };
      delete nextBySession[sessionId];
      const nextTabs = { ...state.openTabsByThread };
      if (thrId && nextTabs[thrId]) {
        nextTabs[thrId] = nextTabs[thrId].filter((id) => id !== sessionId);
      }
      return {
        threadBySession: nextBySession,
        openTabsByThread: nextTabs,
      };
    });
  },
}));
