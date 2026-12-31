import { useEffect, useMemo, useState } from "react";
import type { WorkbenchRow } from "@misty-ui/desktop";
import type { SharedWorkspace } from "@misty/work/spaces/sharedWorkspaces";
import type { SpaceProject } from "@misty/work/tasks/projectTypes";
import { canonicalRepoKey } from "@misty/work/tasks/teamSource";
import { projectRepositoryPort, tasksAPI, useSpaceResource } from "@/features/spaces";
import { updateLocalRepository, type LocalRepositoryEntry } from "./repositoryRegistry";

const remoteCache = new Map<string, string>();
const emptyProjects: SpaceProject[] = [];

/** Returns the cached canonical repo key for a local folder path, if already resolved. */
export function cachedFolderRemoteKey(path: string): string {
  return remoteCache.get(path) ?? "";
}

/** Resolves and caches canonical git remote keys for local Build folders. */
export function useFolderRemotes(
  repos: readonly LocalRepositoryEntry[],
): Readonly<Record<string, string>> {
  const [keys, setKeys] = useState<Record<string, string>>(() => {
    const initial: Record<string, string> = {};
    for (const repo of repos) {
      const cached = remoteCache.get(repo.path);
      if (cached !== undefined) initial[repo.id] = cached;
    }
    return initial;
  });

  useEffect(() => {
    const port = projectRepositoryPort.maybe();
    if (!port) return;
    let live = true;
    const missing = repos.filter(
      (repo) => repo.isGit && repo.executionHostId === "local" && !remoteCache.has(repo.path),
    );
    if (missing.length === 0) {
      const snapshot: Record<string, string> = {};
      for (const repo of repos) {
        const cached = remoteCache.get(repo.path);
        if (cached) snapshot[repo.id] = cached;
      }
      setKeys((prev) => {
        const prevEntries = Object.entries(prev);
        const nextEntries = Object.entries(snapshot);
        if (
          prevEntries.length === nextEntries.length &&
          nextEntries.every(([id, val]) => prev[id] === val)
        )
          return prev;
        return snapshot;
      });
      return;
    }
    void Promise.all(
      missing.map(async (repo) => {
        try {
          const info = await port.remoteInfo(repo.path);
          remoteCache.set(repo.path, canonicalRepoKey(info.url));
        } catch {
          remoteCache.set(repo.path, "");
        }
      }),
    ).then(() => {
      if (!live) return;
      const next: Record<string, string> = {};
      for (const repo of repos) {
        const cached = remoteCache.get(repo.path);
        if (cached) next[repo.id] = cached;
      }
      setKeys(next);
    });
    return () => {
      live = false;
    };
  }, [repos]);

  return keys;
}

/** Reads the active Space's projects using the same resource cache key as Tasks. */
export function useActiveSpaceProjects(spaceId: string | undefined): readonly SpaceProject[] {
  const res = useSpaceResource<SpaceProject[]>(spaceId ? `tasks:projects:${spaceId}` : null, () =>
    tasksAPI.projects(spaceId!).then(({ projects }) => projects),
  );
  return res.data ?? emptyProjects;
}

export interface BuildProjectLinks {
  /** Linked active-Space projects for each local Build folder (empty if unlinked). */
  linkedByRepoId: Readonly<Record<string, readonly SpaceProject[]>>;
  /** Multiplayer Shared Workspace rows folded under each matching local Build folder. */
  sharedRowsByRepoId: Readonly<Record<string, readonly WorkbenchRow[]>>;
  /** Shared Workspace rows that didn't match any local Build folder (stay in fallback Shared). */
  unmatchedSharedRows: readonly WorkbenchRow[];
  /** Active-Space repo-linked projects not yet cloned on this computer. */
  unclonedSpaceProjects: readonly SpaceProject[];
}

/**
 * Matches local Build folders against active-Space projects and Shared Workspaces by canonical
 * repository URL (with per-Space manual link/unlink overrides taking precedence).
 */
export function matchBuildProjects({
  repos,
  remoteKeyByRepoId,
  spaceId,
  spaceProjects,
  sharedWorkspaces,
  sharedRows,
}: {
  repos: readonly LocalRepositoryEntry[];
  remoteKeyByRepoId: Readonly<Record<string, string>>;
  spaceId: string | undefined;
  spaceProjects: readonly SpaceProject[];
  sharedWorkspaces: readonly SharedWorkspace[];
  sharedRows: readonly WorkbenchRow[];
}): BuildProjectLinks {
  const activeProjects = spaceProjects.filter((project) => !project.archived_at);
  const projectById = new Map(activeProjects.map((project) => [project.id, project]));
  const linkedByRepoId: Record<string, SpaceProject[]> = {};
  const claimedProjectIds = new Set<string>();
  const claimedRepoKeys = new Set<string>();
  const repoIdByKey = new Map<string, string>();

  for (const repo of repos) {
    const remoteKey = remoteKeyByRepoId[repo.id] ?? "";
    if (remoteKey) {
      claimedRepoKeys.add(remoteKey);
      if (!repoIdByKey.has(remoteKey)) repoIdByKey.set(remoteKey, repo.id);
    }

    const override = spaceId ? repo.linkedSpaceProjects?.[spaceId] : undefined;
    if (override === "") {
      linkedByRepoId[repo.id] = [];
      continue;
    }
    if (override) {
      const explicit = projectById.get(override);
      if (explicit) {
        linkedByRepoId[repo.id] = [explicit];
        claimedProjectIds.add(explicit.id);
        const explicitKey = canonicalRepoKey(explicit.repository_url);
        if (explicitKey) {
          claimedRepoKeys.add(explicitKey);
          if (!repoIdByKey.has(explicitKey)) repoIdByKey.set(explicitKey, repo.id);
        }
        continue;
      }
    }

    if (remoteKey) {
      const matched = activeProjects.filter(
        (project) => canonicalRepoKey(project.repository_url) === remoteKey,
      );
      linkedByRepoId[repo.id] = matched;
      for (const project of matched) claimedProjectIds.add(project.id);
    } else {
      linkedByRepoId[repo.id] = [];
    }
  }

  const sharedRowsByRepoId: Record<string, WorkbenchRow[]> = {};
  const unmatchedSharedRows: WorkbenchRow[] = [];
  const rowByWorkspaceId = new Map(sharedRows.map((row) => [row.id, row]));

  for (const workspace of sharedWorkspaces) {
    const row = rowByWorkspaceId.get(`shared:${workspace.id}`);
    if (!row) continue;
    const key = canonicalRepoKey(workspace.repo_url);
    const repoId = key ? repoIdByKey.get(key) : undefined;
    if (repoId) {
      (sharedRowsByRepoId[repoId] ??= []).push(row);
    } else {
      unmatchedSharedRows.push(row);
    }
  }

  // Show active-Space projects with a linked repository that isn't cloned locally yet.
  const seenUnclonedKeys = new Set<string>();
  const unclonedSpaceProjects: SpaceProject[] = [];
  for (const project of activeProjects) {
    if (claimedProjectIds.has(project.id)) continue;
    const key = canonicalRepoKey(project.repository_url);
    if (!key || claimedRepoKeys.has(key) || seenUnclonedKeys.has(key)) continue;
    seenUnclonedKeys.add(key);
    unclonedSpaceProjects.push(project);
  }

  return {
    linkedByRepoId,
    sharedRowsByRepoId,
    unmatchedSharedRows,
    unclonedSpaceProjects,
  };
}

/** Hooks up repo remotes, active-Space projects, shared workspace folding, and manual link edits. */
export function useBuildProjectLinks({
  scope,
  repos,
  spaceId,
  sharedWorkspaces,
  sharedRows,
}: {
  scope: string;
  repos: readonly LocalRepositoryEntry[];
  spaceId: string | undefined;
  sharedWorkspaces: readonly SharedWorkspace[];
  sharedRows: readonly WorkbenchRow[];
}) {
  const remoteKeyByRepoId = useFolderRemotes(repos);
  const spaceProjects = useActiveSpaceProjects(spaceId);
  const activeSpaceProjects = useMemo(
    () => spaceProjects.filter((project) => !project.archived_at),
    [spaceProjects],
  );
  const links = useMemo(
    () =>
      matchBuildProjects({
        repos,
        remoteKeyByRepoId,
        spaceId,
        spaceProjects: activeSpaceProjects,
        sharedWorkspaces,
        sharedRows,
      }),
    [activeSpaceProjects, remoteKeyByRepoId, repos, sharedRows, sharedWorkspaces, spaceId],
  );
  const linkSpaceProject = (repo: LocalRepositoryEntry, projectId: string | null) => {
    if (!spaceId) return;
    const next = { ...(repo.linkedSpaceProjects ?? {}) };
    if (projectId === null) delete next[spaceId];
    else next[spaceId] = projectId;
    updateLocalRepository(scope, repo.id, { linkedSpaceProjects: next });
  };
  return { activeSpaceProjects, links, linkSpaceProject };
}
