// Cleaning up this computer's workspaces when another device asks, with the same checks as the dialog here.
import {
  describeMaintenance,
  type MaintenanceGit,
  type MaintenanceRunRow,
} from "@misty-ui/desktop";
import { isElsewhere } from "@misty/work/project/remoteFolder";
import type {
  CleanedUp,
  CleanupItem,
  MaintenanceReport,
} from "@misty/work/workspaces/workspaceRequests";
import { defaults, preferences } from "@/desktop/shell/DesktopLayout/build-page/preferences";
import { activeLayoutView, useWorkspaceStore } from "@/features/app-windows";
import { useProjectRepositoryStore } from "@/features/spaces";
import {
  buildThreadRouteId,
  getBuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import { getWorkspaceCatalog } from "./catalog";
import { useWorkspaceDrafts } from "./files/workspaceDrafts";
import { handleOf } from "./handles";
import type { Owner } from "./openWorkspace";
import { getWorkspaceFolders } from "./workspaceFolder";
import { maintenanceBindings, maintenanceRows } from "./workspaceMaintenanceRows";
import {
  executeMaintenanceCleanup,
  readMaintenanceCheckout,
  readMaintenanceSessions,
  readWorkspacePorts,
  type MaintenanceEvidence,
} from "./workspaceMaintenanceRun";

const READERS = 2;

async function readAll({ account, scope }: Owner) {
  const folders = getWorkspaceFolders(scope);
  // One on another computer is cleaned up there.
  const entries = getWorkspaceCatalog(scope).items.filter(({ id }) => !isElsewhere(folders?.[id]));
  const byProject = useProjectRepositoryStore.getState().byProjectId;
  // Projects are named by a Space, and only their folders matter here.
  const projects = Object.keys(byProject).map((id) => ({ id, name: "" }));
  const bindings = maintenanceBindings(entries, folders, byProject, () => true);
  const roots = [...new Set([...bindings.values()].filter((root): root is string => !!root))];
  const checkouts = new Map<string, MaintenanceEvidence>();
  const waiting = [...roots];
  const read = async () => {
    for (let root = waiting.shift(); root; root = waiting.shift())
      checkouts.set(root, await readMaintenanceCheckout(account, root));
  };
  const sessions = readMaintenanceSessions(scope).catch(() => null);
  await Promise.all([sessions, ...Array.from({ length: READERS }, read)]);
  const running = await sessions;
  const shown = buildThreadRouteId(activeLayoutView(useWorkspaceStore.getState().layout)?.route);
  const checkout = shown && getBuildThread(scope, shown)?.checkoutPath;
  const active = checkout && entries.find(({ id }) => folders?.[id] === checkout)?.id;
  const pinned = (preferences.get(scope) ?? defaults).pinned;
  const found = maintenanceRows({
    account,
    scope,
    entries,
    projects,
    bindings,
    data: {
      checkouts,
      sessions: running,
      ports: running && (await readWorkspacePorts(scope, running)),
    },
    drafts: useWorkspaceDrafts.getState().drafts,
    active,
    pinned,
  });
  // Another device gets a name for each stale worktree that doesn't say where it was.
  const stale = await Promise.all(
    found.staleWorktrees.map(async (item) => ({ ...item, handle: await handleOf(item.id) })),
  );
  return { ...found, stale, entries, projects, bindings, active, pinned };
}

export async function maintenanceReport(owner: Owner): Promise<MaintenanceReport> {
  const { rows, stale } = await readAll(owner);
  const now = Date.now();
  return {
    workspaces: rows.map((row) => {
      const { entry, git, sessions, ports } = row;
      const found = describeMaintenance(row, now);
      const checkout = typeof git === "object" ? git : undefined;
      return {
        id: entry.id,
        name: entry.name,
        archived: entry.archived,
        idle: found.inactive,
        last: found.last,
        details: found.details,
        warnings: found.warnings,
        worktree: checkout?.worktree,
        changed: Boolean(checkout?.changed),
        running: typeof sessions === "object" && sessions.agents + sessions.shells > 0,
        unknown: git === "unknown" || sessions === "unknown" || ports === "unknown",
        action: found.defaultAction ?? undefined,
        seen: checkout && { head: checkout.head ?? null, branch: checkout.branch ?? null },
      };
    }),
    stale: stale.map(({ handle, name }) => ({ id: handle, name })),
  };
}

const settled = ({ id, name, action, status, reason }: MaintenanceRunRow): CleanedUp => ({
  id,
  name,
  action,
  status: status === "pending" || status === "running" ? "cancelled" : status,
  reason,
});

export async function cleanUp(owner: Owner, items: readonly CleanupItem[]): Promise<CleanedUp[]> {
  const { stale, staleWorktrees, expectedGit, entries, projects, bindings, active, pinned } =
    await readAll(owner);
  // What the person looked at counts, not what it is by now.
  const looked = new Map<string, MaintenanceGit>(expectedGit);
  for (const { id, seen } of items) {
    const root = bindings.get(id);
    const now = root ? expectedGit.get(root) : undefined;
    if (root && now && seen)
      looked.set(root, {
        ...now,
        head: now.head === undefined ? undefined : seen.head,
        branch: now.branch === undefined ? undefined : seen.branch,
      });
  }
  const own = new Map(stale.map(({ handle, id }) => [handle, id]));
  let rows: readonly MaintenanceRunRow[] = [];
  await executeMaintenanceCleanup({
    ...owner,
    items: items.map(({ id, action }) =>
      action === "prune-stale"
        ? { kind: "stale", id: own.get(id) ?? id, action }
        : { kind: "workspace", id, action },
    ),
    entries,
    projects,
    staleWorktrees,
    active,
    pinned,
    expectedGit: looked,
    controller: { cancelled: false },
    onProgress: (next) => (rows = next),
  });
  return rows.map(settled);
}
