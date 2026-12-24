import { useEffect, useMemo, type ReactNode } from "react";
import {
  Archive,
  Bot,
  FolderOpen,
  GitBranch,
  MessageSquarePlus,
  Pencil,
  Pin,
  PinOff,
  Trash2,
} from "lucide-react";
import { useRemoteDevicesStore } from "@/features/account";
import {
  parseBotWorkspaceId,
  serverSession,
  useServerConversations,
  useSessionRegistry,
} from "@/features/sessions";
import {
  useWorkspaceThreadsStore,
  type WorkspaceThread,
} from "@/features/sessions/workspace_threads_store";
import { buildWorkspaceThreadRows } from "./WorkspaceThreadRows";
import {
  MenuItem,
  MenuSeparator,
  WorkspaceCardActions,
  type WorkbenchRow,
  type WorkbenchSection,
} from "@misty/ui";
import { hasTauriInternals } from "@/shared/platform/tauri";
import type { WorkspaceView } from "@/features/app-windows";
import { openWorkPage } from "@/desktop/shell/DesktopLayout/space_navigation";
import { AddWorkspaceMenu } from "./AddWorkspaceMenu";
import { OpenElsewhere } from "./ProjectRow";
import { buildWorktreeRow } from "./WorktreeRow";
import { updateLocalRepository, type LocalRepositoryEntry } from "./repository_registry";
import type { LinkedRepository, useWorktrees } from "./worktrees";
import {
  requestWorkspace,
  workspacePath,
  workspaceRouteId,
  type WorkspaceCatalog,
} from "./workspaces/catalog";
import { takeOffList } from "./workspaces/take_off_list";
import type { WorkspaceCardInfo } from "./workspaces/workspace_cards";
import { arrangeWorkspaces } from "./workspaces_helpers";

import { WorkspaceDot } from "@/features/work/WorkspaceDot";

type Open = (view: WorkspaceView) => void;

/** What to call the computer a repository is on. Nothing for this one. */
function nameOfHost(hostId: string, devices: readonly { id: string; name: string }[]) {
  if (hostId === "local") return undefined;
  const name = hostId.slice(hostId.indexOf(":") + 1);
  if (hostId.startsWith("ssh:")) return name;
  return devices.find((device) => device.id === name)?.name || "Another computer";
}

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
  const devices = useRemoteDevicesStore((state) => state.devices);
  const activeWorkspaceId = workspaceRouteId(current?.route);
  const archived = catalog.items.filter((entry) => entry.archived);

  const { repositories, others } = arrangeWorkspaces({
    repos,
    trees,
    items: catalog.items,
    cards,
    activeId: activeWorkspaceId,
  });

  const threadsByWorkspace = useWorkspaceThreadsStore((s) => s.threadsByWorkspace);
  const activeThreadByWorkspace = useWorkspaceThreadsStore((s) => s.activeThreadByWorkspace);
  const threadBySession = useWorkspaceThreadsStore((s) => s.threadBySession);
  const loadedWorkspaces = useWorkspaceThreadsStore((s) => s.loadedWorkspaces);
  const sessionsById = useSessionRegistry((s) => s.sessionsById);
  const serverConversations = useServerConversations((s) =>
    s.account === account ? s.byId : null,
  );
  const { allSessions, deviceNames } = useMemo(() => {
    const names = new Map<string, string>();
    const extras = serverConversations
      ? Object.values(serverConversations)
          .filter((row) => !sessionsById[row.id] && !parseBotWorkspaceId(row.workspace_id))
          .map((row) => {
            const devName = devices.find((d) => d.id === row.device_id)?.name;
            if (devName) names.set(row.id, devName);
            return serverSession(account, row);
          })
      : [];
    return {
      allSessions: [...Object.values(sessionsById), ...extras],
      deviceNames: names,
    };
  }, [account, devices, serverConversations, sessionsById]);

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

  for (const { repo, workspace: matchedRepo, checkouts } of repositories) {
    const repoCard = matchedRepo ? cards.get(matchedRepo.id) : undefined;
    const repoRunning = Boolean(repoCard?.sessions.some((s) => s.state === "working"));
    const repoWaiting = Boolean(repoCard?.sessions.some((s) => s.state === "blocked"));
    const repoDot: WorkbenchRow["statusDot"] = repoRunning
      ? "running"
      : repoWaiting
        ? "waiting"
        : undefined;
    const hostTag = nameOfHost(repo.executionHostId, devices);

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
        {repo.executionHostId === "local" && (
          <MenuItem
            icon={FolderOpen}
            label="Show in folder"
            onSelect={() => void onVisitFolder(repo.path)}
          />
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
          onSelect={() =>
            void takeOffList(scope, "archive", matchedRepo?.id, { id: repo.id, checkouts })
          }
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
              onConfirm: () =>
                void takeOffList(scope, "delete", matchedRepo?.id, { id: repo.id, checkouts }),
            });
          }}
        />
      </>
    );

    rows.push({
      id: `repo:${repo.id}`,
      title: matchedRepo?.name || repo.name,
      detail: hostTag ? hostTag : checkouts.length ? `${checkouts.length}` : undefined,
      keywords: repo.path,
      icon: <WorkspaceDot seed={repo.name || repo.id} />,
      current: Boolean(matchedRepo && matchedRepo.id === activeWorkspaceId),
      statusDot: repoDot,
      count: matchedRepo ? (workspaceCounts.get(matchedRepo.id) ?? 0) : 0,
      onOpen: () => {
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
            elsewhere: deviceNames,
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

    for (const { tree, workspace: matched } of checkouts) {
      rows.push(
        buildWorktreeRow({
          scope,
          repo,
          tree,
          matched,
          card: matched ? cards.get(matched.id) : undefined,
          current: Boolean(matched && matched.id === activeWorkspaceId),
          sessionCount: matched ? (workspaceCounts.get(matched.id) ?? 0) : 0,
          onOpen,
          onVisitFolder,
          onRequestDelete,
        }),
      );
    }
  }

  for (const entry of others) {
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
          <OpenElsewhere route={route} onOpen={onOpen} />
          <MenuSeparator />
          <MenuItem
            label="Remove from list"
            icon={Archive}
            onSelect={() => void takeOffList(scope, "archive", entry.id)}
          />
          <MenuItem
            label="Delete"
            icon={Trash2}
            danger
            onSelect={() => {
              onRequestDelete({
                title: `Delete “${entry.name}”?`,
                what: "This removes the workspace entry from Misty. Files on disk are not deleted.",
                onConfirm: () => void takeOffList(scope, "delete", entry.id),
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
      <AddWorkspaceMenu
        account={account}
        scope={scope}
        archived={archived}
        onOpen={onOpen}
        onOpenClone={onOpenClone}
        onRefreshTrees={onRefreshTrees}
      />
    ),
    empty: rows.length ? undefined : "Add a folder or clone a repository",
    rows,
  };
}
