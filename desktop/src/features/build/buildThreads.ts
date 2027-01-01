import { useMemo, useSyncExternalStore } from "react";
import { accountGlobalKey, createDeviceSettingMap } from "@shared/lib/deviceSettingMap";
import type { TerminalAgentId } from "@features/agents";
import { globalPagePath } from "@app/shell/shellModes";
import { folderOn, isAbsoluteFolder, parseRemoteFolder } from "@misty/core/project/remoteFolder";
import { validTrackerRef } from "@misty/core/workspaces/workspaceList";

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
  mode === "worktree" ? mode : "local";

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
  note: string;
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

const ORIGINS = ["swarm", "automation", "command"] as const;
export type BuildThreadOrigin = (typeof ORIGINS)[number];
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

/** What a chat is called until its first message names it. */
export const newThreadTitle = "New thread";

const emptyState: BuildThreadsState = { threads: [] };
const MOST_THREADS = 2000;
const validThreadId = /^[A-Za-z0-9_-]{4,128}$/;

const makeBuildThreadId = () => `bthr_${crypto.randomUUID().replace(/-/g, "").slice(0, 16)}`;

/** A saved or synced text, trimmed and cut to length; nothing when there is none. */
const textOf = (value: unknown, most: number): string | undefined =>
  typeof value === "string" ? value.trim().slice(0, most) || undefined : undefined;

/** The fields that have a value, so a spread of them never clears another's. */
function given<T extends object>(fields: T): { [K in keyof T]?: NonNullable<T[K]> } {
  return Object.fromEntries(
    Object.entries(fields).filter(([, value]) => value !== undefined),
  ) as never;
}

const timeOf = (value: unknown): number | undefined =>
  typeof value === "number" && Number.isFinite(value) && value > 0 ? value : undefined;

function normalizeStartedBy(raw: unknown, selfId: string): BuildThreadStartedBy | undefined {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return undefined;
  const item = raw as Partial<BuildThreadStartedBy>;
  const conversationId = textOf(item.conversationId, 128);
  if (!conversationId || conversationId === selfId) return undefined;
  return {
    conversationId,
    ...given({ runId: textOf(item.runId, 128), botId: textOf(item.botId, 128) }),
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
    item.worktreeMode === "worktree" || item.worktreeMode === "existing_worktree"
      ? item.worktreeMode
      : "local";
  const createdAt = timeOf(item.createdAt) ?? 0;
  const startedBy = normalizeStartedBy(item.startedBy, item.id);
  const parentThreadId = textOf(item.parentThreadId, 128) ?? startedBy?.conversationId;
  return {
    id: item.id,
    folderId: item.folderId.trim(),
    folderPath: item.folderPath,
    checkoutPath,
    worktreeMode,
    title: textOf(item.title, 120) ?? newThreadTitle,
    started: item.started === true,
    createdAt,
    updatedAt: timeOf(item.updatedAt) ?? createdAt,
    ...given({
      worktreeBranch: textOf(item.worktreeBranch, 160),
      baseBranch: textOf(item.baseBranch, 160),
      carryUncommitted: item.carryUncommitted === true || undefined,
      extraFolders: normalizeExtraFolders(item.extraFolders),
      customTitle: item.customTitle === true || undefined,
      engine: textOf(item.engine, 1000) as TerminalAgentId | undefined,
      engines: normalizeEngines(item.engines),
      parentThreadId: parentThreadId === item.id ? undefined : parentThreadId,
      startedBy,
      deviceId: textOf(item.deviceId, 160),
      deviceName: textOf(item.deviceName, 120),
      hostDeviceId: textOf(item.hostDeviceId, 160),
      hostDeviceName: textOf(item.hostDeviceName, 120),
      folderName: textOf(item.folderName, 256),
      remoteOnly: remoteOnly || undefined,
      childrenFolded: item.childrenFolded === true || undefined,
      labels: normalizeThreadLabels(item.labels),
      pinned: item.pinned === true || undefined,
      pinOrder: Number.isFinite(item.pinOrder) ? item.pinOrder : undefined,
      note: typeof item.note === "string" ? item.note.slice(0, MOST_NOTE_CHARACTERS) : undefined,
      archiveOnMerge: item.archiveOnMerge === true || undefined,
      origin: ORIGINS.find((origin) => origin === item.origin),
      titleFrom: BUILD_TITLE_SOURCES.find((source) => source === item.titleFrom),
      task:
        typeof item.task?.id === "string" && typeof item.task.teamId === "string"
          ? { id: item.task.id, teamId: item.task.teamId }
          : undefined,
      trackerRef: validTrackerRef(item.trackerRef) ? item.trackerRef : undefined,
      archived: item.archived === true || undefined,
    }),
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
    threads: threads.slice(0, MOST_THREADS),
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
  if (!cleaned) return newThreadTitle;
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

interface NewBuildThread {
  folderId: string;
  folderPath: string;
  checkoutPath?: string;
  worktreeMode?: BuildCheckoutMode;
  worktreeBranch?: string;
  baseBranch?: string;
  title?: string;
  /** Set for a title that was given, so nothing puts another in its place. */
  customTitle?: boolean;
  engine?: TerminalAgentId;
  parentThreadId?: string;
  startedBy?: BuildThreadStartedBy;
  deviceId?: string;
  deviceName?: string;
}

/** Who a thread comes from. It never comes from itself. */
function lineageOf(id: string, input: Pick<NewBuildThread, "parentThreadId" | "startedBy">) {
  const startedBy = normalizeStartedBy(input.startedBy, id);
  const parent = input.parentThreadId?.trim() || startedBy?.conversationId;
  return given({ parentThreadId: parent === id ? undefined : parent, startedBy });
}

function newThread(id: string, input: NewBuildThread, untitled: string): BuildThread {
  const now = Date.now();
  return {
    id,
    folderId: input.folderId,
    folderPath: input.folderPath,
    checkoutPath: input.checkoutPath || input.folderPath,
    worktreeMode: input.worktreeMode ?? "local",
    title: input.title?.trim() || untitled,
    started: false,
    createdAt: now,
    updatedAt: now,
    ...lineageOf(id, input),
    ...given({
      worktreeBranch: input.worktreeBranch || undefined,
      baseBranch: input.baseBranch || undefined,
      customTitle: input.customTitle || undefined,
      engine: input.engine || undefined,
      deviceId: input.deviceId?.trim() || undefined,
      deviceName: input.deviceName?.trim() || undefined,
    }),
  };
}

export function createBuildThread(
  scope: string,
  input: NewBuildThread & Pick<BuildThread, "task" | "trackerRef">,
): BuildThread {
  const thread: BuildThread = {
    ...newThread(makeBuildThreadId(), input, newThreadTitle),
    ...given({ task: input.task, trackerRef: input.trackerRef || undefined }),
  };
  storage.set(scope, (current = emptyState) => ({
    ...current,
    threads: [thread, ...current.threads].slice(0, MOST_THREADS),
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
  input: NewBuildThread & {
    id: string;
    origin?: BuildThreadOrigin;
    /** Nobody opened it, so Build still opens the chat its owner was in last. */
    unopened?: boolean;
  },
): BuildThread {
  const id = input.id.trim();
  const existing = getBuildThread(scope, id);
  const made = newThread(id, input, "Agent");

  if (existing) {
    const patch: Partial<Omit<BuildThread, "id" | "createdAt">> = {
      ...(existing.archived ? { archived: false } : {}),
      ...given({
        parentThreadId: existing.parentThreadId ? undefined : made.parentThreadId,
        startedBy: existing.startedBy ? undefined : made.startedBy,
        engine: existing.engine ? undefined : made.engine,
        deviceId: existing.deviceId ? undefined : made.deviceId,
        deviceName: existing.deviceName ? undefined : made.deviceName,
      }),
    };
    if (Object.keys(patch).length > 0) updateBuildThread(scope, id, patch, false);
    return { ...existing, ...patch };
  }

  const thread: BuildThread = { ...made, ...given({ origin: input.origin }), started: true };
  storage.set(scope, (current = emptyState) => ({
    ...current,
    threads: [thread, ...current.threads.filter((item) => item.id !== id)].slice(0, MOST_THREADS),
    ...(input.unopened ? {} : { lastThreadId: id }),
  }));
  emitBuildThreadMutation({ kind: "upsert", scope, threadId: id });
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

/** What another of the person's computers, or the server's copy, says about a thread. */
function syncedFields(remote: SyncedBuildThread) {
  return {
    title: remote.title?.trim() || undefined,
    engine: (remote.engine?.trim() || undefined) as TerminalAgentId | undefined,
    hostDeviceId: remote.host_device_id?.trim() || undefined,
    hostDeviceName: remote.host_device_name?.trim() || undefined,
    folderName: textOf(remote.folder_name, 256),
    worktreeBranch: textOf(remote.worktree_branch, 160),
  };
}

/** Both can be taken back elsewhere, so an empty one clears what is here. */
const syncedState = ({ archived, note }: SyncedBuildThread) => ({
  archived: archived ? true : undefined,
  note: note.slice(0, MOST_NOTE_CHARACTERS) || undefined,
});

/** A thread of this computer. Its folder, checkout and worktree here are NEVER overwritten. */
function mergeOwnThread(
  existing: BuildThread,
  remote: SyncedBuildThread,
  remoteUpdatedAt: number,
): BuildThread {
  const { title, engine, hostDeviceId, hostDeviceName, folderName } = syncedFields(remote);
  const filled = {
    ...existing,
    ...given({
      hostDeviceId: existing.hostDeviceId || hostDeviceId,
      hostDeviceName: existing.hostDeviceName || hostDeviceName,
      folderName: existing.folderName || folderName,
    }),
  };
  if (remoteUpdatedAt > existing.updatedAt)
    return {
      ...filled,
      ...given({ title, engine }),
      ...syncedState(remote),
      updatedAt: remoteUpdatedAt,
    };
  const same =
    filled.hostDeviceId === existing.hostDeviceId &&
    filled.hostDeviceName === existing.hostDeviceName &&
    filled.folderName === existing.folderName;
  return same ? existing : filled;
}

/** A thread of another computer, already here: everything but its paths. */
function mergeOthersThread(
  existing: BuildThread,
  remote: SyncedBuildThread,
  remoteUpdatedAt: number,
): BuildThread {
  if (remoteUpdatedAt < existing.updatedAt) return existing;
  const fields = syncedFields(remote);
  return {
    ...existing,
    ...given({
      ...fields,
      deviceId: fields.hostDeviceId && (existing.deviceId || fields.hostDeviceId),
      deviceName: fields.hostDeviceName && (existing.deviceName || fields.hostDeviceName),
    }),
    ...syncedState(remote),
    worktreeMode: remoteMode(remote.worktree_mode),
    updatedAt: remoteUpdatedAt,
  };
}

/** A thread this computer doesn't have yet: another computer's, or its own, back from the server. */
function addedThread(
  id: string,
  remote: SyncedBuildThread,
  remoteUpdatedAt: number,
  otherComputer: string | undefined,
): BuildThread | undefined {
  const fields = syncedFields(remote);
  const folderPath = remote.folder_path || "";
  if (!otherComputer && !isAbsoluteFolder(folderPath)) return undefined;
  const checkoutPath = remote.checkout_path || folderPath;
  const place = otherComputer
    ? {
        folderId:
          remote.folder_id?.trim() || `remote:${otherComputer}:${fields.folderName ?? "folder"}`,
        folderPath: remoteAddressedPath(otherComputer, folderPath),
        checkoutPath: remoteAddressedPath(otherComputer, checkoutPath),
        deviceId: otherComputer,
        ...given({ deviceName: fields.hostDeviceName }),
        remoteOnly: true,
      }
    : {
        folderId: remote.folder_id?.trim() || `repo-${id}`,
        folderPath,
        checkoutPath: isAbsoluteFolder(checkoutPath) ? checkoutPath : folderPath,
      };
  return {
    id,
    ...place,
    title: "Thread",
    ...given(fields),
    ...given(syncedState(remote)),
    worktreeMode: remoteMode(remote.worktree_mode),
    started: true,
    createdAt: remoteUpdatedAt,
    updatedAt: remoteUpdatedAt,
  };
}

/** Merges Build threads synced from `/v1/me/build-threads` into this computer's store. */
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
      const updatedAt = Date.parse(remote.updated_at || "") || Date.now();
      const host = remote.host_device_id?.trim() || undefined;
      const otherComputer = host && host !== currentDeviceId ? host : undefined;
      const existing = byId.get(id);
      const next = !existing
        ? addedThread(id, remote, updatedAt, otherComputer)
        : existing.remoteOnly || otherComputer
          ? mergeOthersThread(existing, remote, updatedAt)
          : mergeOwnThread(existing, remote, updatedAt);
      if (!next || next === existing) continue;
      byId.set(id, next);
      changed = true;
    }

    if (!changed) return current;
    const merged = [...byId.values()]
      .sort((a, b) => b.updatedAt - a.updatedAt || b.createdAt - a.createdAt)
      .slice(0, MOST_THREADS);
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
