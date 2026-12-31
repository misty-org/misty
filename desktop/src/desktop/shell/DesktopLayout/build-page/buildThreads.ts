import { useMemo, useSyncExternalStore } from "react";
import { accountGlobalKey, createDeviceSettingMap } from "@/shared/lib/deviceSettingMap";
import type { TerminalAgentId } from "@/features/agents";
import { globalPagePath } from "@/desktop/shell/DesktopLayout/navbar/shellModes";
import { folderOn, isAbsoluteFolder, parseRemoteFolder } from "@misty/work/project/remoteFolder";
import { validTrackerRef } from "@misty/work/workspaces/workspaceList";

import {
  normalizeExtraFolders,
  normalizeThreadLabels,
  THREAD_LABEL_PRESETS,
  type BuildCheckoutModeValue,
  type BuildExtraFolder,
  type BuildThreadLabel,
} from "./buildThreadMeta";
export { THREAD_LABEL_PRESETS, type BuildExtraFolder, type BuildThreadLabel };

export type BuildCheckoutMode = BuildCheckoutModeValue;

const remoteMode = (mode: string | undefined): BuildCheckoutMode =>
  mode === "worktree" || mode === "machine" ? mode : "local";

export interface SyncedBuildThread {
  thread_id: string;
  host_device_id: string;
  host_device_name: string;
  folder_id: string;
  folder_name: string;
  folder_path: string;
  checkout_path: string;
  worktree_mode: string;
  worktree_branch?: string;
  title: string;
  engine?: string;
  archived: boolean;
  /** Left out by a server that doesn't keep notes yet. */
  note?: string;
  updated_at: string;
}

export interface BuildThreadHostState {
  isRemote: boolean;
  offline: boolean;
  hostDeviceId?: string;
  hostDeviceName?: string;
}

export interface BuildThreadMutationEvent {
  kind: "upsert" | "delete";
  scope: string;
  threadId: string;
}

const mutationListeners = new Set<(event: BuildThreadMutationEvent) => void>();

export function subscribeBuildThreadMutations(
  listener: (event: BuildThreadMutationEvent) => void,
): () => void {
  mutationListeners.add(listener);
  return () => {
    mutationListeners.delete(listener);
  };
}

function emitBuildThreadMutation(event: BuildThreadMutationEvent): void {
  for (const listener of mutationListeners) {
    try {
      listener(event);
    } catch {
      // Never break local Build thread updates when a sync listener fails.
    }
  }
}

export type BuildThreadOrigin = "swarm" | "automation" | "command";
/** From the least to the most telling. */
export const BUILD_TITLE_SOURCES = ["message", "commit", "pull"] as const;
export type BuildTitleSource = (typeof BUILD_TITLE_SOURCES)[number];
export const MOST_NOTE_CHARACTERS = 4000;

export interface BuildThreadStartedBy {
  conversationId: string;
  runId?: string;
  botId?: string;
}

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
  /** Carry uncommitted changes from the main checkout when creating the new worktree. */
  carryUncommitted?: boolean;
  /** Additional folders attached to this thread, each with its own checkout/worktree choice. */
  extraFolders?: BuildExtraFolder[];
  /** Display title; auto-generated from the first message unless renamed by the user. */
  title: string;
  /** Set when the user explicitly renames the thread so auto-titling never overwrites it. */
  customTitle?: boolean;
  /** Chosen agent engine for this thread. */
  engine?: TerminalAgentId;
  /** Every agent a message was sent to in this thread, the first one first. */
  engines?: TerminalAgentId[];
  /** Parent thread or conversation ID that started this thread. */
  parentThreadId?: string;
  /** Lineage metadata when started by another conversation, run, or Bot. */
  startedBy?: BuildThreadStartedBy;
  /** Chosen execution computer ID when moved away from the folder's default host. */
  deviceId?: string;
  /** Display name of the chosen execution computer. */
  deviceName?: string;
  /** Computer ID where this Build thread's checkout lives (synced across the owner's devices). */
  hostDeviceId?: string;
  /** Display name of the computer where this Build thread's checkout lives. */
  hostDeviceName?: string;
  /** Display name of the folder on its host computer (used when not registered locally). */
  folderName?: string;
  /** True when synced from another computer with no local checkout registered here. */
  remoteOnly?: boolean;
  /** Whether nested child threads under this thread are collapsed in the Build sidebar. */
  childrenFolded?: boolean;
  /** Coloured labels attached to this thread. */
  labels?: BuildThreadLabel[];
  /** True when pinned at the top of Build. */
  pinned?: boolean;
  /** Manual drag sort order among pinned threads. */
  pinOrder?: number;
  /** What the owner wrote down about this chat. An empty one is still open for writing. */
  note?: string;
  /** Archive this chat by itself once its pull request is merged. */
  archiveOnMerge?: boolean;
  /** Who started it, when that wasn't its owner in this window. */
  origin?: BuildThreadOrigin;
  /** What the title was last taken from. A better source replaces it, a worse one never does. */
  titleFrom?: BuildTitleSource;
  /** The task it was started for, and the team that has it. */
  task?: { id: string; teamId: string };
  /** The Linear or Jira issue it was started for. */
  trackerRef?: string;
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
const validThreadId = /^[A-Za-z0-9_-]{4,128}$/;

function makeBuildThreadId(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return `bthr_${crypto.randomUUID().replace(/-/g, "").slice(0, 16)}`;
  }
  return `bthr_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 8)}`;
}

function normalizeStartedBy(raw: unknown, selfId: string): BuildThreadStartedBy | undefined {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return undefined;
  const item = raw as Partial<BuildThreadStartedBy>;
  const conversationId =
    typeof item.conversationId === "string" && item.conversationId.trim()
      ? item.conversationId.trim().slice(0, 128)
      : "";
  if (!conversationId || conversationId === selfId) return undefined;
  return {
    conversationId,
    ...(typeof item.runId === "string" && item.runId.trim()
      ? { runId: item.runId.trim().slice(0, 128) }
      : {}),
    ...(typeof item.botId === "string" && item.botId.trim()
      ? { botId: item.botId.trim().slice(0, 128) }
      : {}),
  };
}

function normalizeEngines(raw: unknown): TerminalAgentId[] | undefined {
  if (!Array.isArray(raw)) return undefined;
  const engines = raw.filter((id): id is string => typeof id === "string" && Boolean(id.trim()));
  return engines.length ? ([...new Set(engines)].slice(0, 32) as TerminalAgentId[]) : undefined;
}

/** The agents of a thread for its row: the one it is set to now, then the others that worked in it. */
export const enginesOf = (thread: Pick<BuildThread, "engine" | "engines">): TerminalAgentId[] => [
  ...new Set([...(thread.engine ? [thread.engine] : []), ...(thread.engines ?? [])]),
];

function normalizeThread(raw: unknown): BuildThread | null {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return null;
  const item = raw as Partial<BuildThread>;
  if (typeof item.id !== "string" || !validThreadId.test(item.id)) return null;
  if (typeof item.folderId !== "string" || !item.folderId.trim()) return null;
  const remoteOnly = item.remoteOnly === true;
  if (
    typeof item.folderPath !== "string" ||
    (!remoteOnly && !isAbsoluteFolder(item.folderPath)) ||
    (remoteOnly && !item.folderPath.trim())
  ) {
    return null;
  }
  const checkoutPath =
    typeof item.checkoutPath === "string" &&
    (isAbsoluteFolder(item.checkoutPath) || (remoteOnly && item.checkoutPath.trim().length > 0))
      ? item.checkoutPath
      : item.folderPath;
  const worktreeMode: BuildCheckoutMode =
    item.worktreeMode === "worktree" ||
    item.worktreeMode === "existing_worktree" ||
    item.worktreeMode === "machine"
      ? item.worktreeMode
      : "local";
  const createdAt =
    typeof item.createdAt === "number" && Number.isFinite(item.createdAt) && item.createdAt > 0
      ? item.createdAt
      : 0;
  const updatedAt =
    typeof item.updatedAt === "number" && Number.isFinite(item.updatedAt) && item.updatedAt > 0
      ? item.updatedAt
      : createdAt;
  const startedBy = normalizeStartedBy(item.startedBy, item.id);
  const rawParent =
    typeof item.parentThreadId === "string" && item.parentThreadId.trim()
      ? item.parentThreadId.trim().slice(0, 128)
      : startedBy?.conversationId;
  const parentThreadId = rawParent && rawParent !== item.id ? rawParent : undefined;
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
    ...(item.carryUncommitted === true ? { carryUncommitted: true } : {}),
    ...(normalizeExtraFolders(item.extraFolders)
      ? { extraFolders: normalizeExtraFolders(item.extraFolders) }
      : {}),
    title:
      typeof item.title === "string" && item.title.trim()
        ? item.title.trim().slice(0, 120)
        : "New thread",
    ...(item.customTitle === true ? { customTitle: true } : {}),
    ...(typeof item.engine === "string" && item.engine.trim()
      ? { engine: item.engine.trim() as TerminalAgentId }
      : {}),
    ...(normalizeEngines(item.engines) ? { engines: normalizeEngines(item.engines) } : {}),
    ...(parentThreadId ? { parentThreadId } : {}),
    ...(startedBy ? { startedBy } : {}),
    ...(typeof item.deviceId === "string" && item.deviceId.trim()
      ? { deviceId: item.deviceId.trim().slice(0, 160) }
      : {}),
    ...(typeof item.deviceName === "string" && item.deviceName.trim()
      ? { deviceName: item.deviceName.trim().slice(0, 120) }
      : {}),
    ...(typeof item.hostDeviceId === "string" && item.hostDeviceId.trim()
      ? { hostDeviceId: item.hostDeviceId.trim().slice(0, 160) }
      : {}),
    ...(typeof item.hostDeviceName === "string" && item.hostDeviceName.trim()
      ? { hostDeviceName: item.hostDeviceName.trim().slice(0, 120) }
      : {}),
    ...(typeof item.folderName === "string" && item.folderName.trim()
      ? { folderName: item.folderName.trim().slice(0, 256) }
      : {}),
    ...(remoteOnly ? { remoteOnly: true } : {}),
    ...(item.childrenFolded === true ? { childrenFolded: true } : {}),
    ...(normalizeThreadLabels(item.labels) ? { labels: normalizeThreadLabels(item.labels) } : {}),
    ...(item.pinned === true ? { pinned: true } : {}),
    ...(typeof item.pinOrder === "number" && Number.isFinite(item.pinOrder)
      ? { pinOrder: item.pinOrder }
      : {}),
    ...(typeof item.note === "string" ? { note: item.note.slice(0, MOST_NOTE_CHARACTERS) } : {}),
    ...(item.archiveOnMerge === true ? { archiveOnMerge: true } : {}),
    ...(item.origin === "swarm" || item.origin === "automation" || item.origin === "command"
      ? { origin: item.origin }
      : {}),
    ...(BUILD_TITLE_SOURCES.includes(item.titleFrom as BuildTitleSource)
      ? { titleFrom: item.titleFrom }
      : {}),
    ...(typeof item.task?.id === "string" && typeof item.task.teamId === "string"
      ? { task: { id: item.task.id, teamId: item.task.teamId } }
      : {}),
    ...(validTrackerRef(item.trackerRef) ? { trackerRef: item.trackerRef } : {}),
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
    threads: threads.slice(0, 2000),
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
  if (path !== "/build" || !query) {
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

const nothingToFollow = () => () => undefined;

export function useBuildThread(
  scope: string | undefined,
  threadId: string | undefined,
): BuildThread | undefined {
  // It reads the one thread, so a change to another draws nothing again.
  const known = Boolean(scope && threadId);
  return useSyncExternalStore(known ? storage.subscribe : nothingToFollow, () =>
    scope && threadId ? getBuildThread(scope, threadId) : undefined,
  );
}

export function getBuildThreadsState(scope: string): BuildThreadsState {
  return storage.get(scope) ?? emptyState;
}

export function getBuildThread(scope: string, threadId: string): BuildThread | undefined {
  return getBuildThreadsState(scope).threads.find((thread) => thread.id === threadId);
}

/** The agent last used in Build for this scope, falling back to the last or most recent thread's agent. */
export function defaultBuildEngine(scope: string): TerminalAgentId | undefined {
  const state = getBuildThreadsState(scope);
  if (state.lastEngine) return state.lastEngine;
  const last = state.lastThreadId
    ? state.threads.find((thread) => thread.id === state.lastThreadId)
    : undefined;
  if (last?.engine) return last.engine;
  return state.threads.find((thread) => thread.engine)?.engine;
}

/** What a chat is called until its first message names it. */
export const newThreadTitle = "New thread";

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
    parentThreadId?: string;
    startedBy?: BuildThreadStartedBy;
    deviceId?: string;
    deviceName?: string;
    /** Set for a title that was given, so the first message doesn't replace it. */
    customTitle?: boolean;
    task?: BuildThread["task"];
    trackerRef?: string;
  },
): BuildThread {
  const now = Date.now();
  const id = makeBuildThreadId();
  const startedBy = normalizeStartedBy(input.startedBy, id);
  const rawParent = input.parentThreadId?.trim() || startedBy?.conversationId;
  const parentThreadId = rawParent && rawParent !== id ? rawParent : undefined;
  const thread: BuildThread = {
    id,
    folderId: input.folderId,
    folderPath: input.folderPath,
    checkoutPath: input.checkoutPath || input.folderPath,
    worktreeMode: input.worktreeMode ?? "local",
    ...(input.worktreeBranch ? { worktreeBranch: input.worktreeBranch } : {}),
    ...(input.baseBranch ? { baseBranch: input.baseBranch } : {}),
    title: input.title?.trim() || newThreadTitle,
    ...(input.engine ? { engine: input.engine } : {}),
    ...(parentThreadId ? { parentThreadId } : {}),
    ...(startedBy ? { startedBy } : {}),
    ...(input.deviceId?.trim() ? { deviceId: input.deviceId.trim() } : {}),
    ...(input.deviceName?.trim() ? { deviceName: input.deviceName.trim() } : {}),
    ...(input.customTitle ? { customTitle: true } : {}),
    ...(input.task ? { task: input.task } : {}),
    ...(input.trackerRef ? { trackerRef: input.trackerRef } : {}),
    started: false,
    createdAt: now,
    updatedAt: now,
  };
  storage.set(scope, (current = emptyState) => ({
    ...current,
    threads: [thread, ...current.threads].slice(0, 2000),
    lastThreadId: thread.id,
    ...(thread.engine ? { lastEngine: thread.engine } : {}),
  }));
  emitBuildThreadMutation({ kind: "upsert", scope, threadId: thread.id });
  return thread;
}

/**
 * Ensures a child agent conversation (e.g. discovered via `started_by`) exists as a persisted
 * Build thread under its parent, preserving its stable conversation ID.
 */
export function ensureChildBuildThread(
  scope: string,
  input: {
    id: string;
    folderId: string;
    folderPath: string;
    checkoutPath?: string;
    worktreeMode?: BuildCheckoutMode;
    worktreeBranch?: string;
    title?: string;
    engine?: TerminalAgentId;
    parentThreadId?: string;
    startedBy?: BuildThreadStartedBy;
    deviceId?: string;
    deviceName?: string;
    baseBranch?: string;
    /** Set for a chat that was given a title, so nothing puts another in its place. */
    customTitle?: boolean;
    origin?: BuildThreadOrigin;
    /** Nobody opened it, so Build still opens the chat its owner was in last. */
    unopened?: boolean;
  },
): BuildThread {
  const cleanId = input.id.trim();
  const existing = getBuildThreadsState(scope).threads.find((thread) => thread.id === cleanId);
  const startedBy = normalizeStartedBy(input.startedBy, cleanId);
  const rawParent = input.parentThreadId?.trim() || startedBy?.conversationId;
  const parentThreadId = rawParent && rawParent !== cleanId ? rawParent : undefined;

  if (existing) {
    const patch: Partial<Omit<BuildThread, "id" | "createdAt">> = {};
    if (existing.archived) patch.archived = false;
    if (!existing.parentThreadId && parentThreadId) patch.parentThreadId = parentThreadId;
    if (!existing.startedBy && startedBy) patch.startedBy = startedBy;
    if (!existing.engine && input.engine) patch.engine = input.engine;
    if (!existing.deviceId && input.deviceId?.trim()) patch.deviceId = input.deviceId.trim();
    if (!existing.deviceName && input.deviceName?.trim())
      patch.deviceName = input.deviceName.trim();
    if (Object.keys(patch).length > 0) updateBuildThread(scope, existing.id, patch, false);
    return { ...existing, ...patch };
  }

  const now = Date.now();
  const thread: BuildThread = {
    id: cleanId,
    folderId: input.folderId,
    folderPath: input.folderPath,
    checkoutPath: input.checkoutPath || input.folderPath,
    worktreeMode: input.worktreeMode ?? "local",
    ...(input.worktreeBranch ? { worktreeBranch: input.worktreeBranch } : {}),
    ...(input.baseBranch ? { baseBranch: input.baseBranch } : {}),
    ...(input.customTitle ? { customTitle: true } : {}),
    ...(input.origin ? { origin: input.origin } : {}),
    title: input.title?.trim() || "Agent",
    ...(input.engine ? { engine: input.engine } : {}),
    ...(parentThreadId ? { parentThreadId } : {}),
    ...(startedBy ? { startedBy } : {}),
    ...(input.deviceId?.trim() ? { deviceId: input.deviceId.trim() } : {}),
    ...(input.deviceName?.trim() ? { deviceName: input.deviceName.trim() } : {}),
    started: true,
    createdAt: now,
    updatedAt: now,
  };
  storage.set(scope, (current = emptyState) => ({
    ...current,
    threads: [thread, ...current.threads.filter((item) => item.id !== cleanId)].slice(0, 2000),
    ...(input.unopened ? {} : { lastThreadId: thread.id }),
  }));
  emitBuildThreadMutation({ kind: "upsert", scope, threadId: thread.id });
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
            // A thread from before its agents were noted keeps the one it had when another is picked.
            ...(thread.started && thread.engine && !thread.engines
              ? { engines: [thread.engine] }
              : {}),
            ...patch,
            ...(patch.parentThreadId === threadId ? { parentThreadId: thread.parentThreadId } : {}),
            title: patch.title !== undefined ? patch.title.trim() || thread.title : thread.title,
            updatedAt: touch ? now : thread.updatedAt,
          }
        : thread,
    ),
  }));
  emitBuildThreadMutation({ kind: "upsert", scope, threadId });
}

/** Notes that an agent was sent a message in this thread. */
export function noteThreadEngine(scope: string, threadId: string, engine: TerminalAgentId): void {
  const thread = getBuildThread(scope, threadId);
  if (!thread || thread.engines?.includes(engine)) return;
  const before = thread.engines ?? (thread.started && thread.engine ? [thread.engine] : []);
  updateBuildThread(scope, threadId, { engines: [...new Set([...before, engine])] }, false);
}

export function toggleBuildThreadChildrenFold(scope: string, threadId: string): void {
  storage.set(scope, (current = emptyState) => ({
    ...current,
    threads: current.threads.map((thread) =>
      thread.id === threadId ? { ...thread, childrenFolded: !thread.childrenFolded } : thread,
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
  storage.set(scope, (current = emptyState) => {
    const removed = current.threads.find((thread) => thread.id === threadId);
    const fallbackParent = removed?.parentThreadId;
    const remaining = current.threads
      .filter((thread) => thread.id !== threadId)
      .map((thread) => {
        if (thread.parentThreadId !== threadId) return thread;
        const nextParent =
          fallbackParent && fallbackParent !== thread.id ? fallbackParent : undefined;
        const nextStartedBy =
          thread.startedBy?.conversationId === threadId
            ? nextParent
              ? { ...thread.startedBy, conversationId: nextParent }
              : undefined
            : thread.startedBy;
        const copy: BuildThread = { ...thread };
        if (nextParent) copy.parentThreadId = nextParent;
        else delete copy.parentThreadId;
        if (nextStartedBy) copy.startedBy = nextStartedBy;
        else delete copy.startedBy;
        return copy;
      });
    return {
      ...current,
      lastThreadId: current.lastThreadId === threadId ? undefined : current.lastThreadId,
      threads: remaining,
    };
  });
  emitBuildThreadMutation({ kind: "delete", scope, threadId });
}

export function removeThreadsForFolder(scope: string, folderId: string): void {
  const removedIds = getBuildThreadsState(scope)
    .threads.filter((thread) => thread.folderId === folderId)
    .map((thread) => thread.id);
  storage.set(scope, (current = emptyState) => {
    const remaining = current.threads.filter((thread) => thread.folderId !== folderId);
    const keepLast = remaining.some((thread) => thread.id === current.lastThreadId);
    return {
      ...current,
      lastThreadId: keepLast ? current.lastThreadId : undefined,
      threads: remaining,
    };
  });
  for (const threadId of removedIds) {
    emitBuildThreadMutation({ kind: "delete", scope, threadId });
  }
}

function remoteAddressedPath(hostDeviceId: string, rawPath: string): string {
  const trimmed = rawPath.trim();
  if (!trimmed) return `device:${encodeURIComponent(hostDeviceId)}:/`;
  if (parseRemoteFolder(trimmed)) return trimmed;
  if (isAbsoluteFolder(trimmed)) return folderOn(`device:${hostDeviceId}`, trimmed);
  return `device:${encodeURIComponent(hostDeviceId)}:/${trimmed.replace(/^\/+/, "")}`;
}

/** An older server says nothing about notes, and then the one here stays. */
const syncedNote = ({ note }: SyncedBuildThread): Pick<BuildThread, "note"> =>
  note === undefined ? {} : { note: note.slice(0, MOST_NOTE_CHARACTERS) || undefined };

/**
 * Merges Build threads synced from `/v1/me/build-threads` into this computer's store.
 * Preserves `hostDeviceId` / `hostDeviceName` metadata and NEVER overwrites local paths.
 */
export function mergeRemoteBuildThreads(
  scope: string,
  remoteThreads: readonly SyncedBuildThread[],
  currentDeviceId: string | null,
): void {
  if (!scope || remoteThreads.length === 0) return;

  storage.set(scope, (current = emptyState) => {
    const byId = new Map<string, BuildThread>(current.threads.map((item) => [item.id, item]));
    let changed = false;

    for (const remote of remoteThreads) {
      const id = remote.thread_id?.trim();
      if (!id || !validThreadId.test(id)) continue;

      const remoteUpdatedAt = Date.parse(remote.updated_at || "") || Date.now();
      const hostDeviceId = remote.host_device_id?.trim() || "";
      const hostDeviceName = remote.host_device_name?.trim() || "";
      const isFromOtherComputer = Boolean(
        hostDeviceId && (!currentDeviceId || hostDeviceId !== currentDeviceId),
      );
      const existing = byId.get(id);

      if (existing) {
        const ownedLocally = !existing.remoteOnly && !isFromOtherComputer;
        if (ownedLocally) {
          // NEVER overwrite local folderPath, checkoutPath, folderId, or worktree settings.
          const nextHostId = existing.hostDeviceId || hostDeviceId || undefined;
          const nextHostName = existing.hostDeviceName || hostDeviceName || undefined;
          const nextFolderName = existing.folderName || remote.folder_name?.trim() || undefined;
          if (remoteUpdatedAt > existing.updatedAt) {
            byId.set(id, {
              ...existing,
              title: remote.title?.trim() || existing.title,
              ...(remote.engine?.trim() ? { engine: remote.engine.trim() as TerminalAgentId } : {}),
              archived: remote.archived ? true : undefined,
              ...syncedNote(remote),
              ...(nextHostId ? { hostDeviceId: nextHostId } : {}),
              ...(nextHostName ? { hostDeviceName: nextHostName } : {}),
              ...(nextFolderName ? { folderName: nextFolderName } : {}),
              updatedAt: remoteUpdatedAt,
            });
            changed = true;
          } else if (
            nextHostId !== existing.hostDeviceId ||
            nextHostName !== existing.hostDeviceName ||
            nextFolderName !== existing.folderName
          ) {
            byId.set(id, {
              ...existing,
              ...(nextHostId ? { hostDeviceId: nextHostId } : {}),
              ...(nextHostName ? { hostDeviceName: nextHostName } : {}),
              ...(nextFolderName ? { folderName: nextFolderName } : {}),
            });
            changed = true;
          }
          continue;
        }

        // Existing remote-only thread: merge newer metadata without touching any local paths.
        if (remoteUpdatedAt >= existing.updatedAt) {
          const nextMode: BuildCheckoutMode = remoteMode(remote.worktree_mode);
          byId.set(id, {
            ...existing,
            title: remote.title?.trim() || existing.title,
            ...(remote.engine?.trim() ? { engine: remote.engine.trim() as TerminalAgentId } : {}),
            worktreeMode: nextMode,
            ...(remote.worktree_branch?.trim()
              ? { worktreeBranch: remote.worktree_branch.trim().slice(0, 160) }
              : {}),
            ...(hostDeviceId ? { hostDeviceId, deviceId: existing.deviceId || hostDeviceId } : {}),
            ...(hostDeviceName
              ? { hostDeviceName, deviceName: existing.deviceName || hostDeviceName }
              : {}),
            ...(remote.folder_name?.trim()
              ? { folderName: remote.folder_name.trim().slice(0, 256) }
              : {}),
            ...(remote.archived ? { archived: true } : { archived: undefined }),
            ...syncedNote(remote),
            updatedAt: remoteUpdatedAt,
          });
          changed = true;
        }
        continue;
      }

      if (isFromOtherComputer) {
        const safeFolderPath = remoteAddressedPath(hostDeviceId, remote.folder_path || "");
        const safeCheckoutPath = remoteAddressedPath(
          hostDeviceId,
          remote.checkout_path || remote.folder_path || "",
        );
        const folderId =
          remote.folder_id?.trim() ||
          `remote:${hostDeviceId}:${remote.folder_name?.trim() || "folder"}`;
        byId.set(id, {
          id,
          folderId,
          folderName: remote.folder_name?.trim() || undefined,
          folderPath: safeFolderPath,
          checkoutPath: safeCheckoutPath,
          worktreeMode: remoteMode(remote.worktree_mode),
          ...(remote.worktree_branch?.trim()
            ? { worktreeBranch: remote.worktree_branch.trim().slice(0, 160) }
            : {}),
          title: remote.title?.trim() || "Thread",
          ...(remote.engine?.trim() ? { engine: remote.engine.trim() as TerminalAgentId } : {}),
          deviceId: hostDeviceId,
          deviceName: hostDeviceName || undefined,
          hostDeviceId,
          hostDeviceName: hostDeviceName || undefined,
          remoteOnly: true,
          started: true,
          ...(remote.archived ? { archived: true } : {}),
          ...syncedNote(remote),
          createdAt: remoteUpdatedAt,
          updatedAt: remoteUpdatedAt,
        });
        changed = true;
      } else if (remote.folder_path && isAbsoluteFolder(remote.folder_path)) {
        // Thread belonging to this same computer recovered from server index.
        const checkoutPath =
          remote.checkout_path && isAbsoluteFolder(remote.checkout_path)
            ? remote.checkout_path
            : remote.folder_path;
        byId.set(id, {
          id,
          folderId: remote.folder_id?.trim() || `repo-${id}`,
          folderName: remote.folder_name?.trim() || undefined,
          folderPath: remote.folder_path,
          checkoutPath,
          worktreeMode: remoteMode(remote.worktree_mode),
          ...(remote.worktree_branch?.trim()
            ? { worktreeBranch: remote.worktree_branch.trim().slice(0, 160) }
            : {}),
          title: remote.title?.trim() || "Thread",
          ...(remote.engine?.trim() ? { engine: remote.engine.trim() as TerminalAgentId } : {}),
          ...(hostDeviceId ? { hostDeviceId } : {}),
          ...(hostDeviceName ? { hostDeviceName } : {}),
          started: true,
          ...(remote.archived ? { archived: true } : {}),
          ...syncedNote(remote),
          createdAt: remoteUpdatedAt,
          updatedAt: remoteUpdatedAt,
        });
        changed = true;
      }
    }

    if (!changed) return current;
    const merged = [...byId.values()]
      .sort((a, b) => b.updatedAt - a.updatedAt || b.createdAt - a.createdAt)
      .slice(0, 2000);
    return { ...current, threads: merged };
  });
}

/**
 * Checks whether a Build thread belongs to another computer and whether that computer is
 * currently offline (meaning the thread must open read-only from its last synced turns).
 */
export function resolveBuildThreadHostState(
  thread: Pick<
    BuildThread,
    "deviceId" | "deviceName" | "hostDeviceId" | "hostDeviceName" | "checkoutPath" | "remoteOnly"
  >,
  currentDeviceId: string | null,
  devices: readonly {
    id: string;
    name?: string;
    online?: boolean;
    host_online?: boolean;
    remote_control?: boolean;
    revoked_at?: string | null;
  }[],
): BuildThreadHostState {
  const remoteFolder = parseRemoteFolder(thread.checkoutPath);
  const rawHost =
    thread.deviceId?.trim() ||
    thread.hostDeviceId?.trim() ||
    (remoteFolder?.kind === "device" ? remoteFolder.name : "");

  if (!rawHost || rawHost === "local") {
    return { isRemote: false, offline: false };
  }
  const plainId = rawHost.startsWith("device:") ? rawHost.slice(7).trim() : rawHost;
  if (!plainId || (currentDeviceId && plainId === currentDeviceId)) {
    return { isRemote: false, offline: false };
  }

  const matched = devices.find((item) => item.id === plainId);
  const hostDeviceName =
    thread.deviceName?.trim() ||
    thread.hostDeviceName?.trim() ||
    matched?.name?.trim() ||
    "Other computer";

  if (!matched) {
    return {
      isRemote: true,
      offline: true,
      hostDeviceId: plainId,
      hostDeviceName,
    };
  }

  const isOnline =
    !matched.revoked_at &&
    Boolean(matched.host_online ?? matched.online) &&
    matched.remote_control !== false;

  return {
    isRemote: true,
    offline: !isOnline,
    hostDeviceId: plainId,
    hostDeviceName,
  };
}
