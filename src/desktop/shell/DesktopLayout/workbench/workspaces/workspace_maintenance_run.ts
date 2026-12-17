// Orca workspace-cleanup-checked-deletion and workspace-cleanup-scan-freshness.
// Copyright (c) 2026 Lovecast Inc., MIT. Recheck every local hold right before cleanup.
import type {
  MaintenanceGit,
  MaintenanceRunRow,
  MaintenanceSelectionItem,
  StaleWorktreeItem,
  WorkspaceProject,
} from "@misty/ui";
import { terminalAPI, useTerminalLive } from "@/features/agents";
import { hasPendingChatEditsIn } from "@/features/agents/project_repository";
import { useProjectRepositoryStore } from "@/features/spaces";
import { invoke } from "@/native/invoke";
import {
  getWorkspaceCatalog,
  removeLocalWorkspace,
  updateLocalWorkspace,
  worktreesChanged,
  type LocalWorkspaceEntry,
} from "./catalog";
import { useWorkspaceDrafts } from "./files/workspace_drafts";
import { validTerminalOrigin } from "./inspector_ports";
import { bindWorkspaceFolder, getWorkspaceFolders } from "./workspace_folder";
import { sessionIds, sessionKey } from "./workspace_sessions";

export type MaintenanceSession = {
  id: string;
  folder: string;
  agent: boolean;
  herdr: boolean;
};
export type MaintenanceEvidence = MaintenanceGit | "unknown" | "folder";

type HostCleanupOutcome =
  | { status: "done" }
  | { status: "kept"; reason: string }
  | { status: "cancelled" };

export interface CleanupController {
  cancelled: boolean;
  activeRequestId?: string;
}

export function validMaintenanceGit(value: MaintenanceGit): boolean {
  const count = (n: number) => Number.isSafeInteger(n) && n >= 0;
  if (
    typeof value.worktree !== "boolean" ||
    typeof value.detached !== "boolean" ||
    typeof value.operation !== "boolean" ||
    !count(value.changed) ||
    !count(value.untracked) ||
    !count(value.conflicts) ||
    value.untracked > value.changed ||
    value.conflicts > value.changed ||
    !(value.ahead === null || count(value.ahead))
  ) {
    return false;
  }
  if (value.locked !== undefined && typeof value.locked !== "boolean") return false;
  if (value.isProjectRoot !== undefined && typeof value.isProjectRoot !== "boolean") return false;
  if (value.writable !== undefined && typeof value.writable !== "boolean") return false;
  if (value.branch !== undefined && value.branch !== null && typeof value.branch !== "string")
    return false;
  if (value.head !== undefined && value.head !== null && typeof value.head !== "string")
    return false;
  if (value.staleWorktrees !== undefined) {
    if (
      !Array.isArray(value.staleWorktrees) ||
      value.staleWorktrees.some(
        (item) =>
          !item ||
          typeof item.name !== "string" ||
          !item.name ||
          typeof item.path !== "string" ||
          !item.path,
      )
    ) {
      return false;
    }
  }
  return true;
}

export async function readMaintenanceCheckout(
  account: string,
  workspaceRoot: string,
): Promise<MaintenanceEvidence> {
  try {
    const value = await invoke<MaintenanceGit | null>("project_workspace_maintenance", {
      account,
      workspaceRoot,
    });
    return value === null ? "folder" : validMaintenanceGit(value) ? value : "unknown";
  } catch {
    return "unknown";
  }
}

export async function readMaintenanceSessions(scope: string): Promise<MaintenanceSession[]> {
  const tabs = await terminalAPI.modeTabs(scope);
  const live = useTerminalLive.getState().byId;
  return tabs
    .filter(
      (tab) => tab.running && (tab.id.startsWith("mode-terminal-") || tab.id.startsWith("tui-")),
    )
    .map(({ id, folder }) => ({
      id,
      folder,
      herdr: id.startsWith("tui-"),
      agent: !!live[id]?.agent,
    }));
}

function normalizeRoot(path: string) {
  return path.replaceAll("\\", "/").normalize("NFC").replace(/\/+$/, "").toLowerCase();
}

export function rootsOverlap(a: string, b: string): boolean {
  const left = normalizeRoot(a);
  const right = normalizeRoot(b);
  if (!left || !right) return false;
  return left === right || left.startsWith(right + "/") || right.startsWith(left + "/");
}

export async function readWorkspacePorts(
  scope: string,
  sessions: readonly MaintenanceSession[],
): Promise<Map<string, number> | null> {
  const terminalIds = sessions
    .filter((s) => !s.herdr && s.id.startsWith("mode-terminal-"))
    .map((s) => s.id);
  const counts = new Map<string, number>();
  if (terminalIds.length === 0) return counts;
  try {
    const reports = await invoke<unknown>("project_terminal_ports", {
      modeScope: scope,
      device: false,
      terminalIds,
    });
    if (!Array.isArray(reports) || reports.some((item) => typeof item === "string")) return null;
    const byId = new Map<string, Set<string>>();
    for (const row of reports) {
      if (
        !row ||
        typeof row !== "object" ||
        typeof (row as { terminalId?: unknown }).terminalId !== "string" ||
        !validTerminalOrigin((row as { origin?: unknown }).origin)
      ) {
        continue;
      }
      const id = (row as { terminalId: string }).terminalId;
      const origin = (row as { origin: string }).origin;
      const set = byId.get(id) ?? new Set<string>();
      set.add(origin);
      byId.set(id, set);
    }
    for (const [id, set] of byId) counts.set(id, set.size);
    return counts;
  } catch {
    return null;
  }
}

export function sortCleanupOrder(
  items: readonly MaintenanceSelectionItem[],
  entries: readonly LocalWorkspaceEntry[],
): MaintenanceSelectionItem[] {
  const byId = new Map(entries.map((e) => [e.id, e]));
  const depth = (id: string) => {
    let steps = 0;
    let cursor = byId.get(id)?.parentId;
    const seen = new Set<string>([id]);
    while (cursor && !seen.has(cursor)) {
      seen.add(cursor);
      steps++;
      cursor = byId.get(cursor)?.parentId;
    }
    return steps;
  };
  const workspaces = items
    .filter((item) => item.kind === "workspace")
    .sort((a, b) => depth(b.id) - depth(a.id));
  const stale = items.filter((item) => item.kind === "stale");
  return [...workspaces, ...stale];
}

function resolveBinding(
  entry: LocalWorkspaceEntry,
  folders: Record<string, string> | undefined,
  projects: Map<string, string>,
  byProject: Record<string, string>,
) {
  const id = entry.projectId;
  const fallback = id && projects.has(id) && Object.hasOwn(byProject, id) ? byProject[id] : undefined;
  return folders && Object.hasOwn(folders, entry.id) ? folders[entry.id] : fallback;
}

function isAncestorOfAny(
  ancestorId: string,
  childIds: ReadonlySet<string>,
  byId: Map<string, LocalWorkspaceEntry>,
): boolean {
  for (const id of childIds) {
    let cursor = byId.get(id)?.parentId;
    const seen = new Set<string>([id]);
    while (cursor && !seen.has(cursor)) {
      if (cursor === ancestorId) return true;
      seen.add(cursor);
      cursor = byId.get(cursor)?.parentId;
    }
  }
  return false;
}

export async function executeMaintenanceCleanup(options: {
  account: string;
  scope: string;
  items: readonly MaintenanceSelectionItem[];
  entries: readonly LocalWorkspaceEntry[];
  projects: readonly WorkspaceProject[];
  staleWorktrees: readonly StaleWorktreeItem[];
  active?: string;
  pinned: readonly string[];
  expectedGit: ReadonlyMap<string, MaintenanceGit>;
  controller: CleanupController;
  onProgress(rows: readonly MaintenanceRunRow[]): void;
}): Promise<boolean> {
  const { account, scope, controller, onProgress } = options;
  const ordered = sortCleanupOrder(options.items, options.entries);
  const entryById = new Map(options.entries.map((e) => [e.id, e]));
  const staleById = new Map(options.staleWorktrees.map((s) => [s.id, s]));
  const projects = new Map(options.projects.map((p) => [p.id, p.name]));

  const rows: MaintenanceRunRow[] = ordered.map((item) => ({
    id: item.id,
    kind: item.kind,
    action: item.action,
    name:
      item.kind === "workspace"
        ? (entryById.get(item.id)?.name ?? item.id)
        : (staleById.get(item.id)?.name ?? item.id),
    status: "pending",
  }));
  const publish = () => onProgress(rows.map((row) => ({ ...row })));
  publish();

  const blockedChildren = new Set<string>();
  let changedWorktrees = false;

  for (let i = 0; i < ordered.length; i++) {
    const item = ordered[i]!;
    const row = rows[i]!;
    if (controller.cancelled) {
      for (let j = i; j < rows.length; j++) rows[j]!.status = "cancelled";
      publish();
      break;
    }
    row.status = "running";
    publish();

    if (item.kind === "stale") {
      const stale = staleById.get(item.id);
      if (!stale) {
        row.status = "kept";
        row.reason = "Stale worktree is no longer listed.";
        publish();
        continue;
      }
      const requestId = crypto.randomUUID();
      controller.activeRequestId = requestId;
      try {
        const outcome = await invoke<HostCleanupOutcome>("project_workspace_cleanup", {
          account,
          requestId,
          action: {
            kind: "pruneStaleWorktree",
            repoRoot: stale.repoRoot,
            name: stale.name,
            expectedPath: stale.path,
          },
        });
        if (outcome.status === "done") {
          row.status = "done";
          changedWorktrees = true;
        } else if (outcome.status === "cancelled") {
          row.status = "cancelled";
          controller.cancelled = true;
        } else {
          row.status = "kept";
          row.reason = outcome.reason;
        }
      } catch {
        row.status = "failed";
        row.reason = "Could not prune stale worktree registration.";
      } finally {
        controller.activeRequestId = undefined;
      }
      publish();
      continue;
    }

    const catalog = getWorkspaceCatalog(scope);
    const liveEntries = catalog.items.length > 0 ? catalog.items : options.entries;
    const liveById = new Map(liveEntries.map((e) => [e.id, e]));
    const liveEntry = liveById.get(item.id);
    if (!liveEntry) {
      row.status = "kept";
      row.reason = "Workspace is no longer in this window.";
      blockedChildren.add(item.id);
      publish();
      continue;
    }
    if (isAncestorOfAny(item.id, blockedChildren, liveById)) {
      row.status = "kept";
      row.reason = "A child workspace was not cleaned up.";
      blockedChildren.add(item.id);
      publish();
      continue;
    }
    if (item.id === options.active) {
      row.status = "kept";
      row.reason = "Workspace is open now.";
      blockedChildren.add(item.id);
      publish();
      continue;
    }
    if (options.pinned.includes("local:" + item.id)) {
      row.status = "kept";
      row.reason = "Workspace is pinned.";
      blockedChildren.add(item.id);
      publish();
      continue;
    }

    const folders = getWorkspaceFolders(scope);
    const byProject = useProjectRepositoryStore.getState().byProjectId;
    const root = resolveBinding(liveEntry, folders, projects, byProject);
    const drafts = useWorkspaceDrafts.getState().drafts;
    let hasDraft = false;
    for (const { owner } of drafts.values()) {
      if (owner.scope !== scope || owner.account !== account) continue;
      if (owner.workspaceId === item.id || (root && rootsOverlap(owner.root, root))) {
        hasDraft = true;
        break;
      }
    }
    if (hasDraft || (root && hasPendingChatEditsIn(root))) {
      row.status = "kept";
      row.reason = "Save or discard unsaved files first.";
      blockedChildren.add(item.id);
      publish();
      continue;
    }

    let sessions: MaintenanceSession[];
    try {
      sessions = await readMaintenanceSessions(scope);
    } catch {
      row.status = "kept";
      row.reason = "Session status unavailable.";
      blockedChildren.add(item.id);
      publish();
      continue;
    }
    const ids = sessionIds(sessionKey(scope, item.id));
    const attached = sessions.filter(
      (s) => (!!root && rootsOverlap(s.folder, root)) || (!s.herdr && ids.includes(s.id)),
    );
    if (attached.length > 0) {
      row.status = "kept";
      row.reason = "Close running terminals before cleanup.";
      blockedChildren.add(item.id);
      publish();
      continue;
    }
    const ports = await readWorkspacePorts(scope, attached);
    if (ports === null) {
      row.status = "kept";
      row.reason = "Port status unavailable.";
      blockedChildren.add(item.id);
      publish();
      continue;
    }
    let portCount = 0;
    for (const s of attached) portCount += ports.get(s.id) ?? 0;
    if (portCount > 0) {
      row.status = "kept";
      row.reason = "Stop listening ports before cleanup.";
      blockedChildren.add(item.id);
      publish();
      continue;
    }

    if (item.action === "archive") {
      updateLocalWorkspace(scope, item.id, { archived: true });
      row.status = "done";
      publish();
      continue;
    }

    if (!root) {
      row.status = "kept";
      row.reason = "Workspace has no linked folder.";
      blockedChildren.add(item.id);
      publish();
      continue;
    }
    const overlapsOther = liveEntries.some((other) => {
      if (other.id === item.id) return false;
      const otherRoot = resolveBinding(other, folders, projects, byProject);
      return Boolean(otherRoot && rootsOverlap(root, otherRoot));
    });
    if (overlapsOther) {
      row.status = "kept";
      row.reason = "Checkout folder is shared with another workspace.";
      blockedChildren.add(item.id);
      publish();
      continue;
    }

    const fresh = await readMaintenanceCheckout(account, root);
    const expected = options.expectedGit.get(root);
    if (typeof fresh !== "object") {
      row.status = "kept";
      row.reason = "Git status unavailable.";
      blockedChildren.add(item.id);
      publish();
      continue;
    }
    if (
      !fresh.worktree ||
      fresh.isProjectRoot ||
      fresh.locked ||
      fresh.writable === false ||
      fresh.operation ||
      fresh.conflicts > 0 ||
      fresh.changed > 0 ||
      fresh.ahead === null ||
      fresh.ahead > 0
    ) {
      row.status = "kept";
      row.reason = "Worktree state changed since review.";
      blockedChildren.add(item.id);
      publish();
      continue;
    }
    if (
      expected &&
      ((expected.head !== undefined && fresh.head !== expected.head) ||
        (expected.branch !== undefined && fresh.branch !== expected.branch))
    ) {
      row.status = "kept";
      row.reason = "Worktree branch or commit changed since review.";
      blockedChildren.add(item.id);
      publish();
      continue;
    }
    if (controller.cancelled) {
      row.status = "cancelled";
      blockedChildren.add(item.id);
      publish();
      continue;
    }

    const requestId = crypto.randomUUID();
    controller.activeRequestId = requestId;
    try {
      const outcome = await invoke<HostCleanupOutcome>("project_workspace_cleanup", {
        account,
        requestId,
        action: {
          kind: "removeWorktree",
          workspaceRoot: root,
          expectedHead: fresh.head ?? null,
          expectedBranch: fresh.branch ?? null,
        },
      });
      if (outcome.status === "done") {
        removeLocalWorkspace(scope, item.id);
        bindWorkspaceFolder(scope, item.id, undefined);
        row.status = "done";
        changedWorktrees = true;
      } else if (outcome.status === "cancelled") {
        row.status = "cancelled";
        blockedChildren.add(item.id);
        controller.cancelled = true;
      } else {
        row.status = "kept";
        row.reason = outcome.reason;
        blockedChildren.add(item.id);
      }
    } catch {
      row.status = "failed";
      row.reason = "Could not remove linked worktree.";
      blockedChildren.add(item.id);
    } finally {
      controller.activeRequestId = undefined;
    }
    publish();
  }

  if (changedWorktrees) worktreesChanged.run(scope);
  return changedWorktrees;
}
