import { useSidePanel } from "@/features/agents";
import { useEffect, useMemo, type ReactNode } from "react";
import {
  Archive,
  ArchiveRestore,
  Bot,
  CalendarClock,
  FolderOpen,
  FolderSearch,
  GitBranch,
  MessageSquarePlus,
  Pencil,
  Pin,
  PinOff,
  Plus,
  Search,
  Server,
  Trash2,
} from "lucide-react";
import { useSessionRegistry } from "@/features/sessions";
import {
  useWorkspaceThreadsStore,
  type WorkspaceThread,
} from "@/features/sessions/workspace_threads_store";
import { buildWorkspaceThreadRows } from "./workspace_thread_rows";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  IconButton,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  WorkspaceCardActions,
  type WorkbenchRow,
  type WorkbenchSection,
} from "@misty/ui";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type { WorkspaceView } from "@/features/app-windows";
import { openWorkPage } from "@/desktop/shell/DesktopLayout/space_navigation";
import { revealDestination } from "@/desktop/shell/DesktopLayout/use_shell_navigation";
import { OpenElsewhere } from "./ProjectRow";
import {
  removeLocalRepository,
  updateLocalRepository,
  type LocalRepositoryEntry,
} from "./repository_registry";
import type { LinkedRepository, useWorktrees } from "./worktrees";
import {
  removeLocalWorkspace,
  requestWorkspace,
  updateLocalWorkspace,
  workspacePath,
  workspaceRouteId,
  type LocalWorkspaceEntry,
  type WorkspaceCatalog,
} from "./workspaces/catalog";
import { canArchiveWorkspace } from "./workspaces/files/workspace_drafts";
import type { WorkspaceCardInfo } from "./workspaces/workspace_cards";
import {
  canonicalWorkspacePath,
  dedupeWorkspacesByPath,
  discoverNestedRepos,
  pickWorkspaceDirectory,
} from "./workspaces_helpers";

import { WorkspaceDot } from "@/features/work/WorkspaceDot";

type Open = (view: WorkspaceView) => void;

export function useWorkspacesSection({
  account,
  scope,
  repos,
  trees,
  onRefreshTrees,
  catalog,
  current,
  cards,
  workspaceCounts,
  onOpen,
  onVisitFolder,
  onCreateWorktree,
  onOpenClone,
  onPickHost,
  onRequestDelete,
  onNewThread,
  onRenameThread,
}: {
  account: string;
  scope: string;
  repos: readonly LocalRepositoryEntry[];
  trees: ReturnType<typeof useWorktrees>["rows"];
  onRefreshTrees(): void;
  catalog: WorkspaceCatalog;
  current: WorkspaceView | undefined;
  cards: ReadonlyMap<string, WorkspaceCardInfo>;
  workspaceCounts: ReadonlyMap<string, number>;
  onOpen: Open;
  onVisitFolder(path: string): Promise<void>;
  onCreateWorktree(repo: LinkedRepository): void;
  onOpenClone(): void;
  onPickHost?(repo: LocalRepositoryEntry): void;
  onRequestDelete(target: { title: string; what: string; onConfirm(): void }): void;
  onNewThread?(workspaceId: string, workspaceName: string, isGit: boolean): void;
  onRenameThread?(
    workspaceId: string,
    workspaceName: string,
    isGit: boolean,
    thread: WorkspaceThread,
  ): void;
}): WorkbenchSection {
  const desktop = hasTauriInternals();
  const activeWorkspaceId = workspaceRouteId(current?.route);
  const archived = catalog.items.filter((entry) => entry.archived);

  const dedupedRepos: LocalRepositoryEntry[] = [];
  const seenRepoPaths = new Set<string>();
  const sortedRepos = [...repos]
    .filter((repo) => !repo.hidden)
    .sort((a, b) => Number(!!b.pinned) - Number(!!a.pinned) || a.name.localeCompare(b.name));
  for (const repo of sortedRepos) {
    const key = canonicalWorkspacePath(repo.path);
    if (key && seenRepoPaths.has(key)) continue;
    if (key) seenRepoPaths.add(key);
    dedupedRepos.push(repo);
  }

  const dedupedWorkspaces = dedupeWorkspacesByPath(catalog.items, cards, activeWorkspaceId);
  const wsByPath = new Map<string, LocalWorkspaceEntry>();
  for (const entry of dedupedWorkspaces) {
    const key = canonicalWorkspacePath(cards.get(entry.id)?.path);
    if (key) wsByPath.set(key, entry);
  }
  const consumedWsIds = new Set<string>();
  const treesByRepo = new Map(trees.map((row) => [row.id, row]));

  const automations = (id: string) => (
    <MenuItem
      icon={CalendarClock}
      label="Automations"
      onSelect={() => {
        openWorkPage(workspacePath(null, id), onOpen);
        useSidePanel.getState().open("automations");
      }}
    />
  );

  const threadsByWorkspace = useWorkspaceThreadsStore((s) => s.threadsByWorkspace);
  const activeThreadByWorkspace = useWorkspaceThreadsStore((s) => s.activeThreadByWorkspace);
  const threadBySession = useWorkspaceThreadsStore((s) => s.threadBySession);
  const loadedWorkspaces = useWorkspaceThreadsStore((s) => s.loadedWorkspaces);
  const sessionsById = useSessionRegistry((s) => s.sessionsById);
  const allSessions = useMemo(() => Object.values(sessionsById), [sessionsById]);

  const workspaceIdsKey = catalog.items
    .filter((i) => !i.archived)
    .map((i) => i.id)
    .join(",");
  useEffect(() => {
    const store = useWorkspaceThreadsStore.getState();
    for (const item of catalog.items) {
      if (item.archived) continue;
      store.ensureDefaultThread(item.id);
      if (!loadedWorkspaces[item.id]) {
        void store.loadThreads(item.id);
      }
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [workspaceIdsKey]);

  const rows: WorkbenchRow[] = [];

  for (const repo of dedupedRepos) {
    const repoKey = canonicalWorkspacePath(repo.path);
    const matchedRepo = repoKey ? wsByPath.get(repoKey) : undefined;
    if (matchedRepo) consumedWsIds.add(matchedRepo.id);
    const repoTrees = treesByRepo.get(repo.id);
    const worktrees = repoTrees?.worktrees ?? [];
    const hasChildren = repo.isGit && worktrees.length > 0;
    const repoCard = matchedRepo ? cards.get(matchedRepo.id) : undefined;
    const repoRunning = Boolean(repoCard?.sessions.some((s) => s.state === "working"));
    const repoWaiting = Boolean(repoCard?.sessions.some((s) => s.state === "blocked"));
    const repoDot: WorkbenchRow["statusDot"] = repoRunning
      ? "running"
      : repoWaiting
        ? "waiting"
        : undefined;
    const hostTag =
      repo.executionHostId && repo.executionHostId !== "local"
        ? repo.executionHostId.replace(/^(?:ssh|device):/, "")
        : undefined;

    const repoActions = (): ReactNode => (
      <>
        {matchedRepo && onNewThread && (
          <MenuItem
            icon={MessageSquarePlus}
            label="New thread"
            onSelect={() => onNewThread(matchedRepo.id, matchedRepo.name || repo.name, repo.isGit)}
          />
        )}
        {repo.isGit && (
          <MenuItem
            icon={GitBranch}
            label="New worktree"
            onSelect={() => onCreateWorktree({ id: repo.id, name: repo.name, path: repo.path })}
          />
        )}
        {matchedRepo && (
          <MenuItem
            icon={Bot}
            label="Start agent"
            onSelect={() =>
              requestWorkspace.run(scope, {
                kind: "card",
                action: "agent",
                id: matchedRepo.id,
                path: repo.path,
              })
            }
          />
        )}
        {matchedRepo && automations(matchedRepo.id)}
        <MenuItem
          icon={FolderOpen}
          label="Show in folder"
          onSelect={() => void onVisitFolder(repo.path)}
        />
        {onPickHost && (
          <MenuItem icon={Server} label="Execution host" onSelect={() => onPickHost(repo)} />
        )}
        <MenuSeparator />
        <MenuItem
          icon={repo.pinned ? PinOff : Pin}
          label={repo.pinned ? "Unpin" : "Pin"}
          onSelect={() => updateLocalRepository(scope, repo.id, { pinned: !repo.pinned })}
        />
        {matchedRepo && (
          <MenuItem
            icon={Pencil}
            label="Rename"
            onSelect={() => requestWorkspace.run(scope, { kind: "edit", id: matchedRepo.id })}
          />
        )}
        {matchedRepo && (
          <OpenElsewhere route={workspacePath(null, matchedRepo.id)} onOpen={onOpen} />
        )}
        <MenuItem
          icon={Archive}
          label="Remove from list"
          onSelect={() => {
            if (matchedRepo && !canArchiveWorkspace(scope, matchedRepo.id)) return;
            if (matchedRepo) updateLocalWorkspace(scope, matchedRepo.id, { archived: true });
            for (const tree of worktrees) {
              const key = canonicalWorkspacePath(tree.path);
              const linked = key ? wsByPath.get(key) : undefined;
              if (linked && linked.id !== matchedRepo?.id && canArchiveWorkspace(scope, linked.id))
                updateLocalWorkspace(scope, linked.id, { archived: true });
            }
            removeLocalRepository(scope, repo.id);
          }}
        />
        <MenuItem
          icon={Trash2}
          label="Delete"
          danger
          onSelect={() => {
            const label = matchedRepo?.name || repo.name;
            onRequestDelete({
              title: `Delete “${label}”?`,
              what: "This removes the workspace and its linked worktree entries from Misty. Files on disk are not deleted.",
              onConfirm: () => {
                if (matchedRepo && !canArchiveWorkspace(scope, matchedRepo.id)) return;
                if (matchedRepo) removeLocalWorkspace(scope, matchedRepo.id);
                for (const tree of worktrees) {
                  const key = canonicalWorkspacePath(tree.path);
                  const linked = key ? wsByPath.get(key) : undefined;
                  if (linked && linked.id !== matchedRepo?.id && canArchiveWorkspace(scope, linked.id))
                    removeLocalWorkspace(scope, linked.id);
                }
                removeLocalRepository(scope, repo.id);
              },
            });
          }}
        />
      </>
    );

    rows.push({
      id: `repo:${repo.id}`,
      title: matchedRepo?.name || repo.name,
      detail: hostTag
        ? hostTag
        : repo.isGit
          ? worktrees.length
            ? `${worktrees.length}`
            : undefined
          : undefined,
      keywords: repo.path,
      icon: <WorkspaceDot seed={repo.name || repo.id} />,
      current: Boolean(matchedRepo && matchedRepo.id === activeWorkspaceId),
      statusDot: repoDot,
      count: matchedRepo ? workspaceCounts.get(matchedRepo.id) ?? 0 : 0,
      onOpen: (event) => {
        if (matchedRepo) {
          openWorkPage(workspacePath(null, matchedRepo.id), onOpen);
        } else if (desktop) {
          requestWorkspace.run(scope, { kind: "new", folder: repo.path, suggestedName: repo.name });
        } else {
          void onVisitFolder(repo.path);
        }
      },
      actions: repoActions,
    });

    if (matchedRepo && onNewThread && onRenameThread) {
      const wsThreads = threadsByWorkspace[matchedRepo.id] ?? [];
      if (wsThreads.length > 0) {
        rows.push(
          ...buildWorkspaceThreadRows({
            scope,
            workspaceId: matchedRepo.id,
            workspaceName: matchedRepo.name || repo.name,
            isGit: repo.isGit,
            threads: wsThreads,
            activeThreadId: activeThreadByWorkspace[matchedRepo.id] ?? "",
            sessions: allSessions,
            threadBySession,
            onOpen,
            callbacks: {
              onNewThread,
              onRenameThread,
              onConfirmDelete: ({ title, what, onConfirm }) => {
                onRequestDelete({ title, what, onConfirm: () => void onConfirm() });
              },
            },
          }),
        );
      }
    }

    if (hasChildren) {
      for (const tree of worktrees) {
        const branch =
          tree.branch?.replace(/^refs\/heads\//, "") ||
          (tree.detached ? "Detached HEAD" : tree.bare ? "Bare repository" : "Worktree");
        const treeKey = canonicalWorkspacePath(tree.path);
        const matched = treeKey ? wsByPath.get(treeKey) : undefined;
        if (matched) consumedWsIds.add(matched.id);
        const card = matched ? cards.get(matched.id) : undefined;
        const running = Boolean(card?.sessions.some((s) => s.state === "working"));
        const waiting = Boolean(card?.sessions.some((s) => s.state === "blocked"));
        const statusDot: WorkbenchRow["statusDot"] = running
          ? "running"
          : waiting
            ? "waiting"
            : undefined;
        const sessionCount = matched ? workspaceCounts.get(matched.id) ?? 0 : 0;
        const terminal = !tree.prunable && !tree.bare;
        const worktreeTitle =
          matched?.name && matched.name !== `${repo.name}, ${branch}`
            ? matched.name
            : branch;
        rows.push({
          id: `tree:${repo.id}:${tree.path}`,
          depth: 1,
          title: worktreeTitle,
          detail: tree.main ? "default" : tree.prunable ? "prunable" : undefined,
          keywords: `${repo.name} ${tree.path}`,
          icon: <GitBranch />,
          current: Boolean(matched && matched.id === activeWorkspaceId),
          statusDot,
          count: sessionCount,
          onOpen: (event) => {
            if (matched) {
              openWorkPage(workspacePath(null, matched.id), onOpen);
            } else if (terminal && desktop) {
              requestWorkspace.run(scope, {
                kind: "new",
                folder: tree.path,
                suggestedName: `${repo.name}, ${branch}`,
              });
            } else {
              void onVisitFolder(tree.path);
            }
          },
          actions: () => (
            <>
              {matched && terminal && (
                <MenuItem
                  icon={Bot}
                  label="Start agent"
                  onSelect={() =>
                    requestWorkspace.run(scope, {
                      kind: "card",
                      action: "agent",
                      id: matched.id,
                      path: tree.path,
                    })
                  }
                />
              )}
              {matched && automations(matched.id)}
              <MenuItem
                icon={FolderOpen}
                label="Show in folder"
                onSelect={() => void onVisitFolder(tree.path)}
              />
              {matched && <OpenElsewhere route={workspacePath(null, matched.id)} onOpen={onOpen} />}
              {matched && (
                <>
                  <MenuSeparator />
                  <MenuItem
                    icon={Pencil}
                    label="Rename"
                    onSelect={() => requestWorkspace.run(scope, { kind: "edit", id: matched.id })}
                  />
                  <MenuItem
                    icon={Archive}
                    label="Remove from list"
                    onSelect={() => {
                      if (canArchiveWorkspace(scope, matched.id))
                        updateLocalWorkspace(scope, matched.id, { archived: true });
                    }}
                  />
                  <MenuItem
                    icon={Trash2}
                    label="Delete"
                    danger
                    onSelect={() => {
                      onRequestDelete({
                        title: `Delete “${worktreeTitle}”?`,
                        what: "This removes the workspace entry from Misty. Files on disk are not deleted.",
                        onConfirm: () => {
                          if (canArchiveWorkspace(scope, matched.id))
                            removeLocalWorkspace(scope, matched.id);
                        },
                      });
                    }}
                  />
                </>
              )}
            </>
          ),
        });
      }
    }
  }

  for (const entry of dedupedWorkspaces) {
    if (consumedWsIds.has(entry.id)) continue;
    const card = cards.get(entry.id);
    const route = workspacePath(null, entry.id);
    const running = Boolean(card?.sessions.some((s) => s.state === "working"));
    const waiting = Boolean(card?.sessions.some((s) => s.state === "blocked"));
    const statusDot: WorkbenchRow["statusDot"] = running
      ? "running"
      : waiting
        ? "waiting"
        : undefined;
    const sessionCount = workspaceCounts.get(entry.id) ?? 0;
    rows.push({
      id: "local:" + entry.id,
      title: entry.name,
      detail: card?.branch,
      keywords: [
        card?.branch,
        ...(card?.sessions.flatMap((item) => [item.label, item.agent]) ?? []),
      ]
        .filter(Boolean)
        .join(" "),
      icon: <WorkspaceDot seed={entry.name || entry.id} />,
      current: activeWorkspaceId === entry.id,
      statusDot,
      count: sessionCount,
      updatedAt: entry.lastActivityAt,
      onOpen: () => openWorkPage(route, onOpen),
      actions: () => (
        <>
          <MenuItem
            label="Rename"
            icon={Pencil}
            onSelect={() => requestWorkspace.run(scope, { kind: "edit", id: entry.id })}
          />
          {card && (
            <WorkspaceCardActions
              linked={!!card.path}
              branch={card.branch === "Detached HEAD" ? undefined : card.branch}
              onAction={(action) =>
                requestWorkspace.run(scope, {
                  kind: "card",
                  action,
                  id: entry.id,
                  path: card.path,
                })
              }
            />
          )}
          {automations(entry.id)}
          <OpenElsewhere route={route} onOpen={onOpen} />
          <MenuSeparator />
          <MenuItem
            label="Remove from list"
            icon={Archive}
            onSelect={() => {
              if (canArchiveWorkspace(scope, entry.id))
                updateLocalWorkspace(scope, entry.id, { archived: true });
            }}
          />
          <MenuItem
            label="Delete"
            icon={Trash2}
            danger
            onSelect={() => {
              onRequestDelete({
                title: `Delete “${entry.name}”?`,
                what: "This removes the workspace entry from Misty. Files on disk are not deleted.",
                onConfirm: () => {
                  if (canArchiveWorkspace(scope, entry.id))
                    removeLocalWorkspace(scope, entry.id);
                },
              });
            }}
          />
        </>
      ),
    });
  }

  return {
    id: "workspaces",
    title: "Workspaces",
    tools: (
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <IconButton label="Add workspace">
            <Plus />
          </IconButton>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          <MenuItem
            icon={FolderOpen}
            label="Add folder"
            onSelect={() => void pickWorkspaceDirectory(account, scope, onRefreshTrees)}
          />
          <MenuItem icon={GitBranch} label="Clone repository" onSelect={onOpenClone} />
          <MenuItem
            icon={FolderSearch}
            label="Discover nested repos"
            onSelect={() => void discoverNestedRepos(scope, onRefreshTrees)}
          />
          <MenuSeparator />
          <MenuItem
            icon={Plus}
            label="New workspace"
            onSelect={() => requestWorkspace.run(scope, { kind: "new" })}
          />
          <MenuSeparator />
          <MenuItem
            label="Switch workspace"
            icon={Search}
            onSelect={() => requestWorkspace.run(scope, { kind: "switch" })}
          />
          {!!archived.length && (
            <MenuSubmenu label="Restore workspace" icon={ArchiveRestore}>
              {archived.map((item) => (
                <MenuItem
                  key={item.id}
                  label={item.name}
                  onSelect={() => {
                    updateLocalWorkspace(scope, item.id, { archived: false });
                    revealDestination(workspacePath(null, item.id), onOpen);
                  }}
                />
              ))}
            </MenuSubmenu>
          )}
        </DropdownMenuContent>
      </DropdownMenu>
    ),
    empty: rows.length ? undefined : "Add a folder or clone a repository",
    rows,
  };
}
