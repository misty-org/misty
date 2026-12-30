import { useMemo } from "react";
import { worktreePrefix } from "@misty/work/workspaces/worktree_names";
import { accountGlobalKey, createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import { createHooks } from "@/shared/lib/seams";

export interface WorktreeAutoCleanupSettings {
  enabled: boolean;
  inactiveDays: number;
  lastCheckedAt?: number;
  lastRunAt?: number;
}

export interface WorktreeCleanupHistoryItem {
  worktreePath: string;
  repoPath: string;
  repoName: string;
  branch: string | null;
  statusAtSelection: string;
  outcome: "removed" | "skipped" | "failed";
  reason?: string;
  settleWarning?: string;
}

export interface WorktreeCleanupRunRecord {
  id: string;
  trigger: "automatic" | "manual";
  startedAt: number;
  finishedAt: number;
  thresholdDays: number;
  removedCount: number;
  skippedCount: number;
  failedCount: number;
  items: WorktreeCleanupHistoryItem[];
}

export const DEFAULT_AUTO_CLEANUP_SETTINGS: WorktreeAutoCleanupSettings = {
  enabled: false,
  inactiveDays: 30,
};

const MAX_HISTORY_RUNS = 200;
const HISTORY_RETENTION_MS = 90 * 86_400_000;

export function normalizeRepoKey(path: string): string {
  const trimmed = path.trim();
  if (trimmed.length <= 1) return trimmed;
  return trimmed.replace(/[\\/]+$/, "");
}

function clampDays(value: unknown, fallback = 30): number {
  if (typeof value !== "number" || !Number.isFinite(value)) return fallback;
  return Math.max(1, Math.min(365, Math.round(value)));
}

function normalizePrefixes(raw: unknown): Record<string, string> | undefined {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return undefined;
  const out: Record<string, string> = {};
  for (const [key, value] of Object.entries(raw as Record<string, unknown>)) {
    const repoKey = normalizeRepoKey(key);
    const prefix = worktreePrefix(value);
    if (!repoKey || prefix === null) continue;
    out[repoKey] = prefix;
  }
  return out;
}

function normalizeAutoCleanup(raw: unknown): WorktreeAutoCleanupSettings | undefined {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return undefined;
  const record = raw as Partial<WorktreeAutoCleanupSettings>;
  return {
    enabled: record.enabled === true,
    inactiveDays: clampDays(record.inactiveDays, 30),
    ...(typeof record.lastCheckedAt === "number" &&
    Number.isFinite(record.lastCheckedAt) &&
    record.lastCheckedAt > 0
      ? { lastCheckedAt: record.lastCheckedAt }
      : {}),
    ...(typeof record.lastRunAt === "number" &&
    Number.isFinite(record.lastRunAt) &&
    record.lastRunAt > 0
      ? { lastRunAt: record.lastRunAt }
      : {}),
  };
}

function normalizeHistoryItem(raw: unknown): WorktreeCleanupHistoryItem | null {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return null;
  const item = raw as Partial<WorktreeCleanupHistoryItem>;
  if (typeof item.worktreePath !== "string" || !item.worktreePath.trim()) return null;
  if (typeof item.repoPath !== "string" || !item.repoPath.trim()) return null;
  const outcome =
    item.outcome === "removed" || item.outcome === "skipped" || item.outcome === "failed"
      ? item.outcome
      : null;
  if (!outcome) return null;
  return {
    worktreePath: item.worktreePath.trim(),
    repoPath: item.repoPath.trim(),
    repoName:
      typeof item.repoName === "string" && item.repoName.trim()
        ? item.repoName.trim()
        : "Repository",
    branch: typeof item.branch === "string" && item.branch.trim() ? item.branch.trim() : null,
    statusAtSelection:
      typeof item.statusAtSelection === "string" && item.statusAtSelection.trim()
        ? item.statusAtSelection.trim()
        : "unknown",
    outcome,
    ...(typeof item.reason === "string" && item.reason.trim()
      ? { reason: item.reason.trim().slice(0, 300) }
      : {}),
    ...(typeof item.settleWarning === "string" && item.settleWarning.trim()
      ? { settleWarning: item.settleWarning.trim().slice(0, 300) }
      : {}),
  };
}

function normalizeHistory(raw: unknown): WorktreeCleanupRunRecord[] | undefined {
  if (!Array.isArray(raw)) return undefined;
  const cutoff = Date.now() - HISTORY_RETENTION_MS;
  const out: WorktreeCleanupRunRecord[] = [];
  for (const entry of raw) {
    if (!entry || typeof entry !== "object" || Array.isArray(entry)) continue;
    const rec = entry as Partial<WorktreeCleanupRunRecord>;
    if (typeof rec.id !== "string" || !rec.id.trim()) continue;
    const finishedAt =
      typeof rec.finishedAt === "number" && Number.isFinite(rec.finishedAt) ? rec.finishedAt : 0;
    if (finishedAt > 0 && finishedAt < cutoff) continue;
    const startedAt =
      typeof rec.startedAt === "number" && Number.isFinite(rec.startedAt)
        ? rec.startedAt
        : finishedAt;
    const items = Array.isArray(rec.items)
      ? rec.items
          .map(normalizeHistoryItem)
          .filter((item): item is WorktreeCleanupHistoryItem => item !== null)
      : [];
    out.push({
      id: rec.id.trim(),
      trigger: rec.trigger === "manual" ? "manual" : "automatic",
      startedAt,
      finishedAt,
      thresholdDays: clampDays(rec.thresholdDays, 30),
      removedCount: typeof rec.removedCount === "number" ? Math.max(0, rec.removedCount) : 0,
      skippedCount: typeof rec.skippedCount === "number" ? Math.max(0, rec.skippedCount) : 0,
      failedCount: typeof rec.failedCount === "number" ? Math.max(0, rec.failedCount) : 0,
      items,
    });
  }
  return out.slice(0, MAX_HISTORY_RUNS);
}

const repoPrefixStorage = createDeviceSettingMap<Record<string, string>>({
  scope: "shell.repo-worktree-prefixes.v1",
  normalize: normalizePrefixes,
  keyOf: accountGlobalKey,
});

const autoCleanupStorage = createDeviceSettingMap<WorktreeAutoCleanupSettings>({
  scope: "shell.worktree-auto-cleanup.v1",
  normalize: normalizeAutoCleanup,
  keyOf: accountGlobalKey,
});

const cleanupHistoryStorage = createDeviceSettingMap<WorktreeCleanupRunRecord[]>({
  scope: "shell.worktree-cleanup-history.v1",
  normalize: normalizeHistory,
  keyOf: accountGlobalKey,
});

const emptyPrefixes: Record<string, string> = {};
const emptyHistory: WorktreeCleanupRunRecord[] = [];

export function useRepoWorktreePrefixes(scope: string | undefined): Record<string, string> {
  return repoPrefixStorage.useEntry(scope) ?? emptyPrefixes;
}

export function useRepoWorktreePrefix(
  scope: string | undefined,
  repoPath: string | undefined,
): string | undefined {
  const all = useRepoWorktreePrefixes(scope);
  return useMemo(() => {
    if (!repoPath) return undefined;
    const key = normalizeRepoKey(repoPath);
    return Object.hasOwn(all, key) ? all[key] : undefined;
  }, [all, repoPath]);
}

export function getRepoWorktreePrefix(scope: string, repoPath: string): string | undefined {
  const all = repoPrefixStorage.get(scope);
  const key = normalizeRepoKey(repoPath);
  return all && Object.hasOwn(all, key) ? all[key] : undefined;
}

export function setRepoWorktreePrefix(
  scope: string,
  repoPath: string,
  prefix: string | undefined,
): void {
  const key = normalizeRepoKey(repoPath);
  if (!key) return;
  if (prefix !== undefined) {
    const clean = worktreePrefix(prefix);
    if (clean === null) throw new Error("Use a valid Git prefix of up to 99 characters.");
    repoPrefixStorage.set(scope, (current = {}) => ({ ...current, [key]: clean }));
    return;
  }
  repoPrefixStorage.set(scope, (current = {}) => {
    if (!Object.hasOwn(current, key)) return current;
    const next = { ...current };
    delete next[key];
    return next;
  });
}

export function useWorktreeAutoCleanupSettings(
  scope: string | undefined,
): WorktreeAutoCleanupSettings {
  return autoCleanupStorage.useEntry(scope) ?? DEFAULT_AUTO_CLEANUP_SETTINGS;
}

export function getWorktreeAutoCleanupSettings(scope: string): WorktreeAutoCleanupSettings {
  return autoCleanupStorage.get(scope) ?? DEFAULT_AUTO_CLEANUP_SETTINGS;
}

export function updateWorktreeAutoCleanupSettings(
  scope: string,
  patch: Partial<WorktreeAutoCleanupSettings>,
): void {
  autoCleanupStorage.set(scope, (current = DEFAULT_AUTO_CLEANUP_SETTINGS) => ({
    ...current,
    ...patch,
    inactiveDays:
      patch.inactiveDays !== undefined
        ? clampDays(patch.inactiveDays, current.inactiveDays)
        : current.inactiveDays,
  }));
}

export function useWorktreeCleanupHistory(
  scope: string | undefined,
): readonly WorktreeCleanupRunRecord[] {
  return cleanupHistoryStorage.useEntry(scope) ?? emptyHistory;
}

export function getWorktreeCleanupHistory(scope: string): readonly WorktreeCleanupRunRecord[] {
  return cleanupHistoryStorage.get(scope) ?? emptyHistory;
}

export function appendWorktreeCleanupRun(scope: string, record: WorktreeCleanupRunRecord): void {
  const cutoff = Date.now() - HISTORY_RETENTION_MS;
  cleanupHistoryStorage.set(scope, (current = []) => {
    const kept = current.filter((item) => item.finishedAt >= cutoff);
    return [record, ...kept].slice(0, MAX_HISTORY_RUNS);
  });
}

export function clearWorktreeCleanupHistory(scope: string): void {
  cleanupHistoryStorage.set(scope, []);
}

export const readyWorktreePrefs = () =>
  Promise.all([
    repoPrefixStorage.ready(),
    autoCleanupStorage.ready(),
    cleanupHistoryStorage.ready(),
  ]);

/** Opens the Build thread branch-name dialog from the composer checkout menu. */
export const requestWorktreeBranchEdit = createHooks<[threadId: string]>();

/** Opens the Build thread multi-folder manager dialog. */
export const requestBuildFoldersEdit = createHooks<[threadId: string]>();

/** Opens the Sweep worktrees dialog for a scope and optional single repository path. */
export const requestWorktreeSweep = createHooks<[scope: string, repoPath?: string]>();
