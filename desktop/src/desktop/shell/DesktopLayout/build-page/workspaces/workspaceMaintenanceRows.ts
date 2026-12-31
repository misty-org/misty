// What a cleanup can offer, put together from what was read of each workspace.
import type {
  MaintenanceEntry,
  MaintenanceGit,
  StaleWorktreeItem,
  WorkspaceProject,
} from "@misty-ui/desktop";
import { hasPendingChatEditsIn } from "@/features/agents/projectRepository";
import type { LocalWorkspaceEntry } from "./catalog";
import type { useWorkspaceDrafts } from "./files/workspaceDrafts";
import {
  rootsOverlap,
  type MaintenanceEvidence,
  type MaintenanceSession,
} from "./workspaceMaintenanceRun";
import { sessionIds, sessionKey } from "./workspaceSessions";

export interface MaintenanceData {
  checkouts: ReadonlyMap<string, MaintenanceEvidence>;
  /** Null when they couldn't be read. Left out while they are read. */
  sessions?: MaintenanceSession[] | null;
  ports?: ReadonlyMap<string, number> | null;
}

/** The folder of each workspace: its own, or the one of its project. */
export const maintenanceBindings = (
  entries: readonly LocalWorkspaceEntry[],
  folders: Record<string, string> | undefined,
  byProject: Record<string, string>,
  knownProject: (id: string) => boolean,
) =>
  new Map(
    entries.map((entry) => {
      const id = entry.projectId;
      const fallback =
        id && knownProject(id) && Object.hasOwn(byProject, id) ? byProject[id] : undefined;
      const root = folders && Object.hasOwn(folders, entry.id) ? folders[entry.id] : fallback;
      return [entry.id, root] as const;
    }),
  );

export function maintenanceRows({
  account,
  scope,
  entries,
  projects,
  bindings,
  data,
  drafts,
  active,
  pinned,
}: {
  account: string;
  scope: string;
  entries: readonly LocalWorkspaceEntry[];
  projects: readonly WorkspaceProject[];
  bindings: ReadonlyMap<string, string | undefined>;
  data?: MaintenanceData;
  drafts: ReturnType<typeof useWorkspaceDrafts.getState>["drafts"];
  active?: string;
  pinned: readonly string[];
}) {
  const names = new Map(projects.map((project) => [project.id, project.name]));
  const rootPairs = [...bindings.entries()].filter(
    (pair): pair is [string, string] => typeof pair[1] === "string" && pair[1].length > 0,
  );
  const parentIds = new Set(entries.map((e) => e.parentId).filter(Boolean));

  const staleMap = new Map<string, StaleWorktreeItem>();
  const expectedGit = new Map<string, MaintenanceGit>();
  for (const entry of entries) {
    const root = bindings.get(entry.id);
    if (!root) continue;
    const ev = data?.checkouts.get(root);
    if (typeof ev !== "object") continue;
    expectedGit.set(root, ev);
    if (!ev.staleWorktrees?.length) continue;
    const projectName = entry.projectId ? names.get(entry.projectId) : undefined;
    for (const wt of ev.staleWorktrees) {
      const id = root + "\0" + wt.name;
      if (!staleMap.has(id)) {
        staleMap.set(id, {
          id,
          name: wt.name,
          repoRoot: root,
          path: wt.path,
          project: projectName,
        });
      }
    }
  }

  const rows = entries.map((entry): MaintenanceEntry => {
    const root = bindings.get(entry.id);
    const git = root ? (data?.checkouts.get(root) ?? "pending") : "unlinked";
    const verified = root && (git === "folder" || typeof git === "object") ? root : undefined;
    const pending = new Set<string>();
    for (const { owner, relative } of drafts.values()) {
      if (owner.scope !== scope || owner.account !== account) continue;
      if (owner.workspaceId === entry.id || (verified && rootsOverlap(owner.root, verified)))
        pending.add(JSON.stringify([owner.root, relative]));
    }
    const ids = sessionIds(sessionKey(scope, entry.id));
    const sessions = data?.sessions?.filter(
      (s) => (!!verified && rootsOverlap(s.folder, verified)) || ids.includes(s.id),
    );
    let ports: number | "pending" | "unknown" = "pending";
    if (data?.ports === null) {
      ports = "unknown";
    } else if (data?.ports instanceof Map && sessions) {
      let total = 0;
      for (const s of sessions) total += data.ports.get(s.id) ?? 0;
      ports = total;
    } else if (data?.sessions === null) {
      ports = "unknown";
    }
    const shared =
      !!verified &&
      rootPairs.some(([id, other]) => id !== entry.id && rootsOverlap(verified, other));
    return {
      entry,
      git,
      active: entry.id === active,
      pinned: pinned.includes("local:" + entry.id),
      project: entry.projectId ? names.get(entry.projectId) : undefined,
      shared,
      hasChildren: parentIds.has(entry.id),
      drafts: pending.size,
      chatDraft: !!verified && hasPendingChatEditsIn(verified),
      ports,
      sessions: sessions
        ? {
            agents: sessions.filter((s) => s.agent).length,
            shells: sessions.filter((s) => !s.agent).length,
          }
        : data?.sessions === null
          ? "unknown"
          : "pending",
    };
  });
  return { rows, staleWorktrees: [...staleMap.values()], expectedGit };
}
