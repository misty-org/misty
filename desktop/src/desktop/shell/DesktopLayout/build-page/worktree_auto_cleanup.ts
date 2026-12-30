import { useEffect } from "react";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  globalScopeKey,
  useNavigationOwner,
} from "@/desktop/shell/DesktopLayout/navbar/shell_modes";
import { getBuildThreadsState } from "./build_threads";
import { getLocalRepositories } from "./repository_registry";
import {
  appendWorktreeCleanupRun,
  getWorktreeAutoCleanupSettings,
  readyWorktreePrefs,
  updateWorktreeAutoCleanupSettings,
  type WorktreeCleanupHistoryItem,
  type WorktreeCleanupRunRecord,
} from "./worktree_prefs";
import { inspectWorktreeInventory, sweepRemoveWorktreeItem } from "./worktree_inventory";
import { getWorkspaceCatalog } from "./workspaces/catalog";
import { getWorkspaceFolders } from "./workspaces/workspace_folder";
import { failureText } from "./worktrees";

const DAY_MS = 86_400_000;
const CHECK_INTERVAL_MS = 24 * 60 * 60 * 1000;
const POLL_INTERVAL_MS = 60 * 60 * 1000;
const STARTUP_DELAY_MS = 15_000;

let activePass: Promise<WorktreeCleanupRunRecord | null> | null = null;

/**
 * Evaluates all local Git repositories and removes inactive, proven-landed/safe worktrees
 * according to the user's automatic cleanup settings and any repository `misty.json` cleanup policy.
 */
export async function runAutoCleanupPass(params: {
  account: string;
  scope: string;
  trigger: "automatic" | "manual";
  forceRun?: boolean;
}): Promise<WorktreeCleanupRunRecord | null> {
  if (activePass) return activePass;
  const run = (async (): Promise<WorktreeCleanupRunRecord | null> => {
    await readyWorktreePrefs();
    const { account, scope, trigger, forceRun = false } = params;
    if (!account || !scope || !hasTauriInternals()) return null;

    const settings = getWorktreeAutoCleanupSettings(scope);
    const repos = getLocalRepositories(scope);
    if (repos.length === 0) {
      updateWorktreeAutoCleanupSettings(scope, { lastCheckedAt: Date.now() });
      return null;
    }

    const buildThreads = getBuildThreadsState(scope).threads;
    const workspaces = getWorkspaceCatalog(scope).items;
    const workspaceFolders = getWorkspaceFolders(scope);
    const groups = await inspectWorktreeInventory({
      account,
      scope,
      repos,
      buildThreads,
      workspaces,
      workspaceFolders,
    });

    const now = Date.now();
    const anyRepoAuto = groups.some((group) =>
      Boolean(
        group.cleanupPolicy?.trusted &&
        group.cleanupPolicy.autoPruneMerged &&
        typeof group.cleanupPolicy.maxWorktreeAgeDays === "number",
      ),
    );

    if (!forceRun && !settings.enabled && !anyRepoAuto) {
      updateWorktreeAutoCleanupSettings(scope, { lastCheckedAt: now });
      return null;
    }

    const matchesKeepRule = (branch: string | null, rules: readonly string[]) => {
      if (!branch || rules.length === 0) return false;
      for (const rawRule of rules) {
        const rule = rawRule.trim();
        const pattern = rule.startsWith("keep:")
          ? rule.slice(5).trim()
          : rule.startsWith("!")
            ? rule.slice(1).trim()
            : "";
        if (!pattern) continue;
        if (pattern.endsWith("*")) {
          if (branch.startsWith(pattern.slice(0, -1))) return true;
        } else if (branch === pattern) {
          return true;
        }
      }
      return false;
    };

    const startedAt = now;
    const items: WorktreeCleanupHistoryItem[] = [];
    let removedCount = 0;
    let skippedCount = 0;
    let failedCount = 0;

    for (const group of groups) {
      if (group.error) continue;
      const repoPolicy = group.cleanupPolicy;
      const trustedPolicy = Boolean(repoPolicy?.trusted);
      const repoAge =
        trustedPolicy && typeof repoPolicy?.maxWorktreeAgeDays === "number"
          ? Math.max(1, Math.min(365, repoPolicy.maxWorktreeAgeDays))
          : undefined;
      const repoAutoEnabled = Boolean(
        trustedPolicy && repoPolicy?.autoPruneMerged && repoAge !== undefined,
      );
      const activeForRepo = settings.enabled || forceRun || repoAutoEnabled;
      if (!activeForRepo) continue;

      const thresholdDays = repoAge ?? settings.inactiveDays;
      const thresholdMs = thresholdDays * DAY_MS;

      for (const item of group.items) {
        if (!item.safeToSweep) continue;
        if (matchesKeepRule(item.raw.branch, repoPolicy?.cleanupRules ?? [])) continue;
        if (item.lastActivityAt <= 0 || now - item.lastActivityAt < thresholdMs) {
          continue;
        }
        try {
          const outcome = await sweepRemoveWorktreeItem({
            account,
            scope,
            item,
            buildThreads,
            allowUnsafe: false,
            forceDirty: false,
            skipSettle: false,
            allowSettleFailure: true,
          });
          if (outcome.status === "done") {
            removedCount += 1;
            items.push({
              worktreePath: item.raw.path,
              repoPath: item.repoPath,
              repoName: item.repoName,
              branch: item.raw.branch,
              statusAtSelection: item.statusLabel,
              outcome: "removed",
              ...(outcome.settleWarning ? { settleWarning: outcome.settleWarning } : {}),
            });
          } else if (outcome.status === "needsTrust") {
            skippedCount += 1;
            items.push({
              worktreePath: item.raw.path,
              repoPath: item.repoPath,
              repoName: item.repoName,
              branch: item.raw.branch,
              statusAtSelection: item.statusLabel,
              outcome: "skipped",
              reason: `Cleanup script in ${outcome.file} is not trusted for its current SHA-256 digest.`,
            });
          } else if (outcome.status === "kept") {
            skippedCount += 1;
            items.push({
              worktreePath: item.raw.path,
              repoPath: item.repoPath,
              repoName: item.repoName,
              branch: item.raw.branch,
              statusAtSelection: item.statusLabel,
              outcome: "skipped",
              reason: outcome.reason,
            });
          } else if (outcome.status === "settleFailed") {
            failedCount += 1;
            items.push({
              worktreePath: item.raw.path,
              repoPath: item.repoPath,
              repoName: item.repoName,
              branch: item.raw.branch,
              statusAtSelection: item.statusLabel,
              outcome: "failed",
              reason: outcome.error,
            });
          }
        } catch (error) {
          failedCount += 1;
          items.push({
            worktreePath: item.raw.path,
            repoPath: item.repoPath,
            repoName: item.repoName,
            branch: item.raw.branch,
            statusAtSelection: item.statusLabel,
            outcome: "failed",
            reason: failureText(error),
          });
        }
      }
    }

    const finishedAt = Date.now();
    updateWorktreeAutoCleanupSettings(scope, {
      lastCheckedAt: finishedAt,
      ...(items.length > 0 || trigger === "manual" ? { lastRunAt: finishedAt } : {}),
    });

    if (items.length === 0 && trigger === "automatic") {
      return null;
    }

    const record: WorktreeCleanupRunRecord = {
      id:
        typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
          ? crypto.randomUUID()
          : `wcr_${finishedAt}`,
      trigger,
      startedAt,
      finishedAt,
      thresholdDays: settings.inactiveDays,
      removedCount,
      skippedCount,
      failedCount,
      items,
    };
    appendWorktreeCleanupRun(scope, record);
    return record;
  })();

  activePass = run;
  try {
    return await run;
  } finally {
    if (activePass === run) activePass = null;
  }
}

/**
 * Runs a startup check and periodic background check for automatic cleanup of inactive landed
 * worktrees. Never touches worktrees unless enabled by user settings or repository `misty.json`.
 */
export function useWorktreeAutoCleanupRunner(enabled: boolean): void {
  const { account, profile, windowId } = useNavigationOwner();

  useEffect(() => {
    if (!enabled || !account || !windowId || !hasTauriInternals()) return;
    const scope = globalScopeKey(account, profile, windowId);
    let disposed = false;

    const maybeRun = async () => {
      if (disposed) return;
      await readyWorktreePrefs();
      if (disposed) return;
      const current = getWorktreeAutoCleanupSettings(scope);
      const last = current.lastCheckedAt ?? 0;
      if (last > 0 && Date.now() - last < CHECK_INTERVAL_MS) return;
      await runAutoCleanupPass({ account, scope, trigger: "automatic" }).catch(() => undefined);
    };

    const startupTimer = window.setTimeout(() => {
      void maybeRun();
    }, STARTUP_DELAY_MS);
    const interval = window.setInterval(() => {
      void maybeRun();
    }, POLL_INTERVAL_MS);

    return () => {
      disposed = true;
      window.clearTimeout(startupTimer);
      window.clearInterval(interval);
    };
  }, [account, enabled, profile, windowId]);
}
