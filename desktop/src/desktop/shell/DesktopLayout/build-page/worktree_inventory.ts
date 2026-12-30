import { invoke } from "@/native/invoke";
import { hasPendingChatEditsIn, repositoryForgeAPI } from "@/features/agents/project_repository";
import { useSessionRegistry } from "@/features/sessions";
import { checkoutChanged } from "@/shared/lib/checkout_updates";
import { parseRemoteFolder } from "@misty/work/project/remote_folder";
import { updateBuildThread, type BuildThread } from "./build_threads";
import type { LocalRepositoryEntry } from "./repository_registry";
import {
  removeLocalWorkspace,
  worktreesChanged,
  type LocalWorkspaceEntry,
} from "./workspaces/catalog";
import { useWorkspaceDrafts } from "./workspaces/files/workspace_drafts";
import { bindWorkspaceFolder } from "./workspaces/workspace_folder";
import { rootsOverlap } from "./workspaces/workspace_maintenance_run";
import { useWorkspaceStructuredSessionStore } from "./workspaces/workspace_structured_session_store";
import { failureText } from "./worktrees";

export interface InspectedSettleInfo {
  hasSettle: boolean;
  trusted: boolean;
  sourceFile: string | null;
  sha256: string | null;
  command: string | null;
  configRoot: string | null;
}

export interface RepoCleanupPolicyInfo {
  enabled: boolean;
  maxWorktreeAgeDays: number | null;
  autoPruneMerged: boolean;
  cleanupRules: string[];
  branchPrefix: string | null;
  sourceFile: string | null;
  sha256: string | null;
  trusted: boolean;
}

export interface InspectedWorktree {
  name: string;
  path: string;
  repoRoot: string;
  branch: string | null;
  head: string | null;
  detached: boolean;
  locked: boolean;
  prunable: boolean;
  exists: boolean;
  changed: number;
  untracked: number;
  conflicts: number;
  operation: boolean;
  ahead: number | null;
  behind: number | null;
  mergedIntoDefault: boolean | null;
  commitsAheadOfDefault: number | null;
  atBaseCommit: boolean;
  writable: boolean;
  isProjectRoot: boolean;
  hasTrackedTerminals: boolean;
  lastActivityMs: number | null;
  settle: InspectedSettleInfo;
}

export interface RepoWorktreeInspection {
  repoRoot: string;
  defaultBranch: string | null;
  cleanupPolicy: RepoCleanupPolicyInfo;
  worktrees: InspectedWorktree[];
}

export type WorktreeStatusKind =
  "landed" | "at-base" | "clean" | "dirty" | "unpushed" | "review" | "in-use" | "stale" | "unknown";

export interface WorktreePrChip {
  number: number;
  title: string;
  state: "open" | "merged" | "closed";
  url: string;
  headSha?: string | null;
  isDraft: boolean;
}

export interface WorktreeLinkedOwner {
  kind: "thread" | "workspace";
  id: string;
  title: string;
  active: boolean;
}

export interface WorktreeItemView {
  id: string;
  repoId: string;
  repoName: string;
  repoPath: string;
  defaultBranch: string | null;
  raw: InspectedWorktree;
  statusKind: WorktreeStatusKind;
  statusLabel: string;
  statusReason: string;
  safeToSweep: boolean;
  unsafeReasons: string[];
  pr: WorktreePrChip | null;
  prMergedHeadMatch: boolean;
  owners: WorktreeLinkedOwner[];
  activeRun: boolean;
  hasDrafts: boolean;
  lastActivityAt: number;
}

export interface RepoWorktreeGroup {
  repo: LocalRepositoryEntry;
  defaultBranch: string | null;
  cleanupPolicy: RepoCleanupPolicyInfo | null;
  items: WorktreeItemView[];
  error?: string;
}

export type SweepRemoveOutcome =
  | {
      status: "done";
      settleRan: boolean;
      settleOutput: string | null;
      settleWarning: string | null;
    }
  | { status: "kept"; reason: string }
  | {
      status: "needsTrust";
      file: string;
      sha256: string;
      command: string;
      configRoot: string;
    }
  | {
      status: "settleFailed";
      error: string;
      timedOut: boolean;
      exitCode: number | null;
      stdout: string;
      stderr: string;
    }
  | { status: "cancelled" };

function normalizePath(path: string): string {
  return path.replaceAll("\\", "/").normalize("NFC").replace(/\/+$/, "").toLowerCase();
}

function activeThreadSet(threads: readonly BuildThread[]): Set<string> {
  const active = new Set<string>();
  const live = useWorkspaceStructuredSessionStore.getState().sessions;
  const registry = useSessionRegistry.getState().sessionsById;
  for (const thread of threads) {
    if (live[thread.id]?.activeRunId) {
      active.add(thread.id);
      continue;
    }
    const status = registry[thread.id]?.status;
    if (status === "working" || status === "needs_you") {
      active.add(thread.id);
    }
  }
  return active;
}

function classifyWorktree(params: {
  wt: InspectedWorktree;
  repo: LocalRepositoryEntry;
  defaultBranch: string | null;
  pr: WorktreePrChip | null;
  owners: WorktreeLinkedOwner[];
  activeRun: boolean;
  hasDrafts: boolean;
  lastActivityAt: number;
}): WorktreeItemView {
  const { wt, repo, defaultBranch, pr, owners, activeRun, hasDrafts, lastActivityAt } = params;
  const prMergedHeadMatch = Boolean(
    pr &&
    pr.state === "merged" &&
    wt.changed === 0 &&
    wt.untracked === 0 &&
    wt.conflicts === 0 &&
    (!pr.headSha || !wt.head || pr.headSha === wt.head),
  );
  const landed = wt.mergedIntoDefault === true || prMergedHeadMatch;

  const unsafeReasons: string[] = [];
  if (activeRun) unsafeReasons.push("Active agent run in this worktree");
  if (wt.hasTrackedTerminals) unsafeReasons.push("Running terminal inside this worktree");
  if (hasDrafts) unsafeReasons.push("Unsaved editor changes in this worktree");
  if (wt.isProjectRoot) unsafeReasons.push("Linked project folder");
  if (wt.locked) unsafeReasons.push("Worktree is locked");
  if (!wt.writable && wt.exists) unsafeReasons.push("Folder is not writable");
  if (wt.operation) unsafeReasons.push("Git operation in progress");
  if (wt.conflicts > 0) {
    unsafeReasons.push(`${wt.conflicts} merge ${wt.conflicts === 1 ? "conflict" : "conflicts"}`);
  }
  if (wt.changed > 0 || wt.untracked > 0) {
    const parts: string[] = [];
    if (wt.changed > 0) {
      parts.push(`${wt.changed} uncommitted ${wt.changed === 1 ? "change" : "changes"}`);
    }
    if (wt.untracked > 0) {
      parts.push(`${wt.untracked} untracked`);
    }
    unsafeReasons.push(parts.join(", "));
  }
  if (wt.detached) unsafeReasons.push("Detached HEAD");

  if (!wt.prunable) {
    if (wt.ahead !== null && wt.ahead > 0 && !landed) {
      unsafeReasons.push(`${wt.ahead} unpushed ${wt.ahead === 1 ? "commit" : "commits"}`);
    }
    if (!landed && !wt.atBaseCommit) {
      if (wt.commitsAheadOfDefault !== null && wt.commitsAheadOfDefault > 0) {
        const baseName = defaultBranch ?? "default branch";
        unsafeReasons.push(
          `${wt.commitsAheadOfDefault} unmerged ${wt.commitsAheadOfDefault === 1 ? "commit" : "commits"} ahead of ${baseName}`,
        );
      } else if (wt.ahead === null && wt.mergedIntoDefault === null) {
        unsafeReasons.push("Merge and upstream status could not be verified");
      } else if (wt.ahead === null && wt.mergedIntoDefault === false) {
        unsafeReasons.push("Not merged into default branch");
      }
    }
  }

  let statusKind: WorktreeStatusKind;
  let statusLabel: string;
  let statusReason: string;

  if (wt.prunable) {
    statusKind = "stale";
    statusLabel = "Stale";
    statusReason = "Worktree directory is missing on disk and can be pruned.";
  } else if (activeRun || wt.hasTrackedTerminals) {
    statusKind = "in-use";
    statusLabel = "In use";
    statusReason = activeRun
      ? "An agent run is currently active in this worktree."
      : "A running terminal is open inside this worktree.";
  } else if (wt.changed > 0 || wt.untracked > 0 || wt.conflicts > 0 || hasDrafts || wt.operation) {
    statusKind = "dirty";
    statusLabel = "Dirty";
    statusReason = unsafeReasons[0] ?? "Uncommitted changes exist in this worktree.";
  } else if (wt.atBaseCommit && !wt.locked && !wt.detached) {
    statusKind = "at-base";
    statusLabel = "At base";
    statusReason = `Clean worktree still at ${defaultBranch ?? "base"} commit with no new commits.`;
  } else if (landed && !wt.locked && !wt.detached) {
    statusKind = "landed";
    statusLabel = "Landed";
    statusReason = prMergedHeadMatch
      ? `Pull request #${pr!.number} merged at this commit.`
      : `All commits are included in ${defaultBranch ?? "the default branch"}.`;
  } else if (wt.ahead !== null && wt.ahead > 0) {
    statusKind = "unpushed";
    statusLabel = "Unpushed";
    statusReason = `${wt.ahead} local ${wt.ahead === 1 ? "commit" : "commits"} not pushed to upstream.`;
  } else if (wt.ahead === 0 && !wt.locked && !wt.detached) {
    statusKind = "clean";
    statusLabel = "Clean";
    statusReason = "Clean and pushed, but not yet merged into the default branch.";
  } else {
    statusKind = "review";
    statusLabel = "Review";
    statusReason = unsafeReasons[0] ?? "Review branch state before removing.";
  }

  const safeToSweep =
    unsafeReasons.length === 0 && !wt.isProjectRoot && (wt.prunable || wt.atBaseCommit || landed);

  return {
    id: `${repo.path}\0${wt.path}`,
    repoId: repo.id,
    repoName: repo.name,
    repoPath: repo.path,
    defaultBranch,
    raw: wt,
    statusKind,
    statusLabel,
    statusReason,
    safeToSweep,
    unsafeReasons,
    pr,
    prMergedHeadMatch,
    owners,
    activeRun,
    hasDrafts,
    lastActivityAt,
  };
}

function normalizePrState(raw: string): "open" | "merged" | "closed" {
  const upper = raw.trim().toUpperCase();
  if (upper === "MERGED") return "merged";
  if (upper === "CLOSED") return "closed";
  return "open";
}

export async function inspectWorktreeInventory(params: {
  account: string;
  scope: string;
  repos: readonly LocalRepositoryEntry[];
  buildThreads: readonly BuildThread[];
  workspaces: readonly LocalWorkspaceEntry[];
  workspaceFolders: Record<string, string> | undefined;
  repoPathFilter?: string;
}): Promise<RepoWorktreeGroup[]> {
  const { account, scope, buildThreads, workspaces, workspaceFolders, repoPathFilter } = params;
  if (!account) return [];
  const filterNorm = repoPathFilter ? normalizePath(repoPathFilter) : null;
  const targets: LocalRepositoryEntry[] = params.repos.filter((repo) => {
    if (repo.hidden || !repo.isGit) return false;
    if (parseRemoteFolder(repo.path)) return false;
    if (filterNorm && normalizePath(repo.path) !== filterNorm) return false;
    return true;
  });

  // Also include repositories referenced only by legacy workspaces when not filtering to one repo.
  if (!filterNorm && workspaceFolders) {
    const knownNorm = new Set(targets.map((repo) => normalizePath(repo.path)));
    const extraFolders = new Set<string>();
    for (const ws of workspaces) {
      const folder = workspaceFolders[ws.id];
      if (!folder || parseRemoteFolder(folder)) continue;
      if (knownNorm.has(normalizePath(folder))) continue;
      extraFolders.add(folder);
    }
    for (const folder of extraFolders) {
      try {
        const info = await invoke<{
          repo_root?: string;
          repo_name?: string;
          bare?: boolean;
        } | null>("host_git_info", { account, path: folder });
        if (!info?.repo_root || info.bare) continue;
        const rootNorm = normalizePath(info.repo_root);
        if (knownNorm.has(rootNorm)) continue;
        knownNorm.add(rootNorm);
        targets.push({
          id: `legacy-${rootNorm}`,
          name:
            info.repo_name || info.repo_root.split(/[\\/]/).filter(Boolean).pop() || "Repository",
          path: info.repo_root,
          isGit: true,
          executionHostId: "local",
          addedAt: 0,
        });
      } catch {
        // Ignore folders that are not linked or not Git repositories.
      }
    }
  }
  if (targets.length === 0) return [];

  const activeThreads = activeThreadSet(buildThreads);
  const drafts = useWorkspaceDrafts.getState().drafts;

  const groups: RepoWorktreeGroup[] = [];
  const queue = [...targets];
  const worker = async () => {
    while (queue.length > 0) {
      const repo = queue.shift()!;
      try {
        const [inspection, prs] = await Promise.all([
          invoke<RepoWorktreeInspection>("project_worktree_inspect_repo", {
            account,
            repoRoot: repo.path,
          }),
          repositoryForgeAPI.pullRequests(repo.path, "all").catch(() => []),
        ]);

        const prByBranch = new Map<string, WorktreePrChip>();
        for (const pr of prs) {
          const branchKey = pr.headRef?.trim();
          if (!branchKey) continue;
          const state = normalizePrState(pr.state);
          const existing = prByBranch.get(branchKey);
          // Prefer open > merged > closed, or higher PR number.
          const rank = (s: "open" | "merged" | "closed") =>
            s === "merged" ? 2 : s === "open" ? 1 : 0;
          if (
            !existing ||
            rank(state) > rank(existing.state) ||
            (rank(state) === rank(existing.state) && pr.number > existing.number)
          ) {
            prByBranch.set(branchKey, {
              number: pr.number,
              title: pr.title,
              state,
              url: pr.url,
              headSha: pr.headSha ?? pr.ciHeadSha ?? null,
              isDraft: pr.isDraft,
            });
          }
        }

        const items = inspection.worktrees.map((wt) => {
          const wtNorm = normalizePath(wt.path);
          const owners: WorktreeLinkedOwner[] = [];
          let activeRun = false;
          let lastActivityAt = wt.lastActivityMs ?? 0;

          for (const thread of buildThreads) {
            if (normalizePath(thread.checkoutPath) !== wtNorm) continue;
            const isActive = activeThreads.has(thread.id);
            if (isActive) activeRun = true;
            owners.push({
              kind: "thread",
              id: thread.id,
              title: thread.title,
              active: isActive,
            });
            lastActivityAt = Math.max(lastActivityAt, thread.updatedAt || thread.createdAt || 0);
          }

          if (workspaceFolders) {
            for (const ws of workspaces) {
              const folder = workspaceFolders[ws.id];
              if (!folder || normalizePath(folder) !== wtNorm) continue;
              owners.push({
                kind: "workspace",
                id: ws.id,
                title: ws.name,
                active: false,
              });
              lastActivityAt = Math.max(lastActivityAt, ws.lastActivityAt ?? 0, ws.visitedAt ?? 0);
            }
          }

          let hasDrafts = hasPendingChatEditsIn(wt.path);
          if (!hasDrafts) {
            for (const { owner } of drafts.values()) {
              if (
                owner.account === account &&
                owner.scope === scope &&
                rootsOverlap(owner.root, wt.path)
              ) {
                hasDrafts = true;
                break;
              }
            }
          }

          const pr = wt.branch ? (prByBranch.get(wt.branch) ?? null) : null;
          return classifyWorktree({
            wt,
            repo,
            defaultBranch: inspection.defaultBranch,
            pr,
            owners,
            activeRun,
            hasDrafts,
            lastActivityAt,
          });
        });

        groups.push({
          repo,
          defaultBranch: inspection.defaultBranch,
          cleanupPolicy: inspection.cleanupPolicy,
          items,
        });
      } catch (error) {
        groups.push({
          repo,
          defaultBranch: null,
          cleanupPolicy: null,
          items: [],
          error: failureText(error),
        });
      }
    }
  };

  await Promise.all([worker(), worker(), worker()]);
  const order = new Map(targets.map((r, i) => [r.id, i]));
  groups.sort((a, b) => (order.get(a.repo.id) ?? 0) - (order.get(b.repo.id) ?? 0));
  return groups;
}

export async function sweepRemoveWorktreeItem(params: {
  account: string;
  scope: string;
  item: WorktreeItemView;
  buildThreads: readonly BuildThread[];
  allowUnsafe?: boolean;
  forceDirty?: boolean;
  skipSettle?: boolean;
  allowSettleFailure?: boolean;
}): Promise<SweepRemoveOutcome> {
  const {
    account,
    scope,
    item,
    buildThreads,
    allowUnsafe = false,
    forceDirty = false,
    skipSettle = false,
    allowSettleFailure = false,
  } = params;
  const requestId =
    typeof crypto !== "undefined" && typeof crypto.randomUUID === "function"
      ? crypto.randomUUID()
      : `${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;

  const outcome = await invoke<SweepRemoveOutcome>("project_worktree_sweep_remove", {
    account,
    requestId,
    request: {
      repoRoot: item.raw.repoRoot,
      worktreePath: item.raw.path,
      worktreeName: item.raw.name,
      expectedHead: item.raw.head,
      expectedBranch: item.raw.branch,
      prunable: item.raw.prunable,
      prMergedHeadMatch: item.prMergedHeadMatch,
      allowUnsafe,
      forceDirty,
      skipSettle,
      allowSettleFailure,
    },
  });

  if (outcome.status === "done") {
    const wtNorm = normalizePath(item.raw.path);
    for (const thread of buildThreads) {
      if (
        normalizePath(thread.checkoutPath) === wtNorm &&
        thread.checkoutPath !== thread.folderPath
      ) {
        updateBuildThread(
          scope,
          thread.id,
          {
            checkoutPath: thread.folderPath,
            worktreeMode: "local",
            worktreeBranch: undefined,
          },
          false,
        );
      }
    }
    for (const owner of item.owners) {
      if (owner.kind === "workspace") {
        removeLocalWorkspace(scope, owner.id);
        bindWorkspaceFolder(scope, owner.id, undefined);
      }
    }
    worktreesChanged.run(scope);
    checkoutChanged(item.raw.repoRoot);
  }

  return outcome;
}
