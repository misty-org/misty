import { useMemo } from "react";
import { accountGlobalKey, createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import type { TerminalAgentId } from "@/features/agents";
import { globalPagePath } from "@/desktop/shell/DesktopLayout/shell_modes";
import { isAbsoluteFolder } from "@misty/work/project/remote_folder";

export type BuildCheckoutMode = "local" | "worktree";

export interface BuildThread {
  /** Stable thread ID, also used directly as the agent conversation/session ID. */
  id: string;
  /** ID of the owning folder entry in repository_registry. */
  folderId: string;
  /** Root folder path (main checkout or plain folder). */
  folderPath: string;
  /** Working directory for chat, files, diffs, and terminal (folderPath or .worktrees/<dir>). */
  checkoutPath: string;
  /** Local main checkout vs isolated worktree; locked once started is true. */
  worktreeMode: BuildCheckoutMode;
  /** Branch name when isolated in a worktree (or optional custom branch before first send). */
  worktreeBranch?: string;
  /** Optional base branch chosen before creating the worktree. */
  baseBranch?: string;
  /** Display title; auto-generated from the first message unless renamed by the user. */
  title: string;
  /** Set when the user explicitly renames the thread so auto-titling never overwrites it. */
  customTitle?: boolean;
  /** Chosen agent engine for this thread. */
  engine?: TerminalAgentId;
  /** True after the first message is sent (locks Local vs Worktree mode). */
  started: boolean;
  archived?: boolean;
  createdAt: number;
  updatedAt: number;
}

export interface BuildThreadsState {
  threads: BuildThread[];
  lastThreadId?: string;
  lastEngine?: TerminalAgentId;
}

const emptyState: BuildThreadsState = { threads: [] };
const validThreadId = /^[A-Za-z0-9_-]{4,80}$/;

function makeBuildThreadId(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return `bthr_${crypto.randomUUID().replace(/-/g, "").slice(0, 16)}`;
  }
  return `bthr_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 8)}`;
}

function normalizeThread(raw: unknown): BuildThread | null {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return null;
  const item = raw as Partial<BuildThread>;
  if (typeof item.id !== "string" || !validThreadId.test(item.id)) return null;
  if (typeof item.folderId !== "string" || !item.folderId.trim()) return null;
  if (typeof item.folderPath !== "string" || !isAbsoluteFolder(item.folderPath)) return null;
  const checkoutPath =
    typeof item.checkoutPath === "string" && isAbsoluteFolder(item.checkoutPath)
      ? item.checkoutPath
      : item.folderPath;
  const worktreeMode: BuildCheckoutMode = item.worktreeMode === "worktree" ? "worktree" : "local";
  const createdAt =
    typeof item.createdAt === "number" && Number.isFinite(item.createdAt) && item.createdAt > 0
      ? item.createdAt
      : 0;
  const updatedAt =
    typeof item.updatedAt === "number" && Number.isFinite(item.updatedAt) && item.updatedAt > 0
      ? item.updatedAt
      : createdAt;
  return {
    id: item.id,
    folderId: item.folderId.trim(),
    folderPath: item.folderPath,
    checkoutPath,
    worktreeMode,
    ...(typeof item.worktreeBranch === "string" && item.worktreeBranch.trim()
      ? { worktreeBranch: item.worktreeBranch.trim().slice(0, 160) }
      : {}),
    ...(typeof item.baseBranch === "string" && item.baseBranch.trim()
      ? { baseBranch: item.baseBranch.trim().slice(0, 160) }
      : {}),
    title:
      typeof item.title === "string" && item.title.trim()
        ? item.title.trim().slice(0, 120)
        : "New thread",
    ...(item.customTitle === true ? { customTitle: true } : {}),
    ...(typeof item.engine === "string" && item.engine.trim()
      ? { engine: item.engine.trim() as TerminalAgentId }
      : {}),
    started: item.started === true,
    ...(item.archived === true ? { archived: true } : {}),
    createdAt,
    updatedAt,
  };
}

function normalizeState(raw: unknown): BuildThreadsState | undefined {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return undefined;
  const record = raw as Partial<BuildThreadsState>;
  const seen = new Set<string>();
  const threads: BuildThread[] = [];
  if (Array.isArray(record.threads)) {
    for (const item of record.threads) {
      const normalized = normalizeThread(item);
      if (!normalized || seen.has(normalized.id)) continue;
      seen.add(normalized.id);
      threads.push(normalized);
    }
  }
  return {
    threads: threads.slice(0, 500),
    ...(typeof record.lastThreadId === "string" && seen.has(record.lastThreadId)
      ? { lastThreadId: record.lastThreadId }
      : {}),
    ...(typeof record.lastEngine === "string" && record.lastEngine.trim()
      ? { lastEngine: record.lastEngine.trim() as TerminalAgentId }
      : {}),
  };
}

const storage = createDeviceSettingMap<BuildThreadsState>({
  scope: "shell.build-threads.v1",
  normalize: normalizeState,
  keyOf: accountGlobalKey,
});

export function buildThreadPath(threadId: string): string {
  return `${globalPagePath("workbench")}?${new URLSearchParams({ thread: threadId })}`;
}

export function buildThreadRouteId(route?: string): string | undefined {
  const [path, query] = route?.split("?") ?? [];
  if (
    (path !== "/build" &&
      path !== "/work" &&
      path !== "/editor" &&
      !path?.endsWith("/workbench") &&
      !path?.endsWith("/editor")) ||
    !query
  ) {
    return undefined;
  }
  const id = new URLSearchParams(query).get("thread");
  return id && validThreadId.test(id) ? id : undefined;
}

export function autoTitleFromPrompt(prompt: string): string {
  const firstLine =
    prompt
      .split(/\r?\n/)
      .map((line) => line.trim())
      .find(Boolean) ?? "";
  const cleaned = firstLine.replace(/\s+/g, " ").trim();
  if (!cleaned) return "New thread";
  return cleaned.length > 64 ? cleaned.slice(0, 64).trimEnd() : cleaned;
}

export function useBuildThreadsState(scope: string | undefined): BuildThreadsState {
  return storage.useEntry(scope) ?? emptyState;
}

export function useBuildThreads(scope: string | undefined): BuildThread[] {
  const state = useBuildThreadsState(scope);
  return useMemo(
    () =>
      state.threads
        .filter((thread) => !thread.archived)
        .sort((a, b) => b.updatedAt - a.updatedAt || b.createdAt - a.createdAt),
    [state.threads],
  );
}

export function useArchivedBuildThreads(scope: string | undefined): BuildThread[] {
  const state = useBuildThreadsState(scope);
  return useMemo(
    () =>
      state.threads
        .filter((thread) => thread.archived)
        .sort((a, b) => b.updatedAt - a.updatedAt || b.createdAt - a.createdAt),
    [state.threads],
  );
}

export function useBuildThread(
  scope: string | undefined,
  threadId: string | undefined,
): BuildThread | undefined {
  const state = useBuildThreadsState(scope);
  return useMemo(
    () => (threadId ? state.threads.find((thread) => thread.id === threadId) : undefined),
    [state.threads, threadId],
  );
}

export function getBuildThreadsState(scope: string): BuildThreadsState {
  return storage.get(scope) ?? emptyState;
}

export function createBuildThread(
  scope: string,
  input: {
    folderId: string;
    folderPath: string;
    checkoutPath?: string;
    worktreeMode?: BuildCheckoutMode;
    worktreeBranch?: string;
    baseBranch?: string;
    title?: string;
    engine?: TerminalAgentId;
  },
): BuildThread {
  const now = Date.now();
  const thread: BuildThread = {
    id: makeBuildThreadId(),
    folderId: input.folderId,
    folderPath: input.folderPath,
    checkoutPath: input.checkoutPath || input.folderPath,
    worktreeMode: input.worktreeMode ?? "local",
    ...(input.worktreeBranch ? { worktreeBranch: input.worktreeBranch } : {}),
    ...(input.baseBranch ? { baseBranch: input.baseBranch } : {}),
    title: input.title?.trim() || "New thread",
    ...(input.engine ? { engine: input.engine } : {}),
    started: false,
    createdAt: now,
    updatedAt: now,
  };
  storage.set(scope, (current = emptyState) => ({
    ...current,
    threads: [thread, ...current.threads].slice(0, 500),
    lastThreadId: thread.id,
    ...(thread.engine ? { lastEngine: thread.engine } : {}),
  }));
  return thread;
}

export function updateBuildThread(
  scope: string,
  threadId: string,
  patch: Partial<Omit<BuildThread, "id" | "createdAt">>,
  touch = true,
): void {
  const now = Date.now();
  storage.set(scope, (current = emptyState) => ({
    ...current,
    ...(patch.engine ? { lastEngine: patch.engine } : {}),
    threads: current.threads.map((thread) =>
      thread.id === threadId
        ? {
            ...thread,
            ...patch,
            title: patch.title !== undefined ? patch.title.trim() || thread.title : thread.title,
            updatedAt: touch ? now : thread.updatedAt,
          }
        : thread,
    ),
  }));
}

export function rememberBuildThreadVisit(scope: string, threadId: string): void {
  storage.set(scope, (current = emptyState) =>
    current.lastThreadId === threadId ? current : { ...current, lastThreadId: threadId },
  );
}

export function archiveBuildThread(scope: string, threadId: string): void {
  updateBuildThread(scope, threadId, { archived: true });
}

export function restoreBuildThread(scope: string, threadId: string): void {
  updateBuildThread(scope, threadId, { archived: false });
}

export function removeBuildThread(scope: string, threadId: string): void {
  storage.set(scope, (current = emptyState) => ({
    ...current,
    lastThreadId: current.lastThreadId === threadId ? undefined : current.lastThreadId,
    threads: current.threads.filter((thread) => thread.id !== threadId),
  }));
}

export function removeThreadsForFolder(scope: string, folderId: string): void {
  storage.set(scope, (current = emptyState) => {
    const remaining = current.threads.filter((thread) => thread.folderId !== folderId);
    const keepLast = remaining.some((thread) => thread.id === current.lastThreadId);
    return {
      ...current,
      lastThreadId: keepLast ? current.lastThreadId : undefined,
      threads: remaining,
    };
  });
}
