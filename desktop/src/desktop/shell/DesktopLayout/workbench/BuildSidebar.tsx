import {
  type DragEvent,
  type Ref,
  useEffect,
  useImperativeHandle,
  useMemo,
  useRef,
  useState,
} from "react";
import { useShallow } from "zustand/react/shallow";
import { ArchiveRestore, FolderPlus, FolderSearch, Plus, Server, Users } from "lucide-react";
import {
  Button,
  ButtonStack,
  ConfirmDeleteDialog,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  IconButton,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  NavGroupHeading,
  NavList,
  NavRow,
  NavRowLabel,
  Text,
  notify,
  type WorkbenchRow,
  type WorkbenchSection,
} from "@misty/ui";
import { useRemoteDevicesStore } from "@/features/account";
import {
  activeLayoutView,
  spaceWindow,
  useWorkspaceStore,
  type WorkspaceView,
} from "@/features/app-windows";
import type { TerminalAgentId } from "@/features/agents";
import { useSessionRegistry, type UnifiedSessionStatus } from "@/features/sessions";
import { useWindowSpace } from "@/features/spaces";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { openWorkPage, openWorkspaceRouteIn } from "@/desktop/shell/DesktopLayout/space_navigation";
import { AddProjectDialog } from "./AddProjectDialog";
import {
  archiveBuildThread,
  buildThreadPath,
  buildThreadRouteId,
  createBuildThread,
  removeThreadsForFolder,
  restoreBuildThread,
  updateBuildThread,
  useArchivedBuildThreads,
  useBuildThreads,
  type BuildCheckoutMode,
  type BuildThread,
} from "./build_threads";
import { BuildFolderGroup } from "./BuildSidebarRows";
import { DeleteBuildThreadDialog, RenameBuildItemDialog } from "./BuildThreadDialogs";
import {
  removeLocalRepository,
  updateLocalRepository,
  useRepositoryRegistry,
  type LocalRepositoryEntry,
} from "./repository_registry";
import { admitLocalFolder } from "./RepositoryTreeSection";
import { ArchivedSharedMenu, useSharedRows } from "./shared/SharedRows";
import { SharedWorkspaceDialogs } from "./shared/SharedWorkspaceDialogs";
import { shareWorkspace } from "./shared/shared_actions";
import { sharedHere } from "./shared/shared_native";
import { WorkSidebarList } from "./WorkSidebarList";
import { useWorkspaceStructuredSessionStore } from "./workspaces/workspace_structured_session_store";
import { discoverNestedRepos, pickWorkspaceDirectory } from "./workspaces_helpers";
import { failureText, revealWorktree } from "./worktrees";

type Open = (view: WorkspaceView) => void;

function hostTagOf(hostId: string, devices: readonly { id: string; name: string }[]) {
  if (hostId === "local") return undefined;
  const id = hostId.slice(hostId.indexOf(":") + 1);
  if (hostId.startsWith("ssh:")) return id;
  return devices.find((device) => device.id === id)?.name || "Remote";
}

type BuildSidebarDialogsHandle = {
  openAdd(): void;
  openRename(
    target:
      { kind: "folder"; repo: LocalRepositoryEntry } | { kind: "thread"; thread: BuildThread },
  ): void;
  openDeleteThread(thread: BuildThread): void;
  openRemoveFolder(repo: LocalRepositoryEntry): void;
};

function BuildSidebarDialogs({
  ref,
  account,
  scope,
  onAdded,
}: {
  ref: Ref<BuildSidebarDialogsHandle>;
  account: string;
  scope: string;
  onAdded(added: LocalRepositoryEntry): void;
}) {
  const [adding, setAdding] = useState(false);
  const [renaming, setRenaming] = useState<
    { kind: "folder"; repo: LocalRepositoryEntry } | { kind: "thread"; thread: BuildThread } | null
  >(null);
  const [deletingThread, setDeletingThread] = useState<BuildThread | null>(null);
  const [removingFolder, setRemovingFolder] = useState<LocalRepositoryEntry | null>(null);

  useImperativeHandle(
    ref,
    () => ({
      openAdd: () => setAdding(true),
      openRename: (target) => setRenaming(target),
      openDeleteThread: (thread) => setDeletingThread(thread),
      openRemoveFolder: (repo) => setRemovingFolder(repo),
    }),
    [],
  );

  return (
    <>
      <AddProjectDialog
        open={adding}
        account={account}
        scope={scope}
        onClose={() => setAdding(false)}
        onAdded={onAdded}
      />
      <RenameBuildItemDialog
        open={Boolean(renaming)}
        title={renaming?.kind === "folder" ? "Rename folder" : "Rename thread"}
        initialValue={
          renaming?.kind === "folder"
            ? renaming.repo.name
            : renaming?.kind === "thread"
              ? renaming.thread.title
              : ""
        }
        onClose={() => setRenaming(null)}
        onSave={(nextName) => {
          if (!renaming) return;
          if (renaming.kind === "folder") {
            updateLocalRepository(scope, renaming.repo.id, { name: nextName });
          } else {
            updateBuildThread(
              scope,
              renaming.thread.id,
              { title: nextName, customTitle: true },
              false,
            );
          }
        }}
      />
      <DeleteBuildThreadDialog
        account={account}
        scope={scope}
        thread={deletingThread}
        onClose={() => setDeletingThread(null)}
      />
      <ConfirmDeleteDialog
        open={Boolean(removingFolder)}
        onOpenChange={(open) => {
          if (!open) setRemovingFolder(null);
        }}
        title={`Remove “${removingFolder?.name ?? "workspace"}”?`}
        what="This removes the workspace and its thread list from Misty. Files on disk are not deleted."
        confirmLabel="Remove"
        onConfirm={() => {
          if (!removingFolder) return;
          removeThreadsForFolder(scope, removingFolder.id);
          removeLocalRepository(scope, removingFolder.id);
          setRemovingFolder(null);
        }}
      />
    </>
  );
}

export function BuildSidebar({
  account,
  scope,
  onOpen,
}: {
  account: string;
  scope: string;
  onOpen: Open;
}) {
  const desktop = hasTauriInternals();
  const currentRoute = useWorkspaceStore((state) => activeLayoutView(state.layout)?.route);
  const activeThreadId = buildThreadRouteId(currentRoute);
  const windowSpace = useWindowSpace();
  const devices = useRemoteDevicesStore((state) => state.devices);
  const shared = useSharedRows(windowSpace, currentRoute, onOpen);
  const dialogsRef = useRef<BuildSidebarDialogsHandle | null>(null);

  const rawRepos = useRepositoryRegistry(scope);
  const repos = useMemo(
    () =>
      rawRepos
        .filter((repo) => !repo.hidden)
        .sort((a, b) => Number(!!b.pinned) - Number(!!a.pinned) || a.name.localeCompare(b.name)),
    [rawRepos],
  );
  const threads = useBuildThreads(scope);
  const archivedThreads = useArchivedBuildThreads(scope);

  const hydrateSessions = useSessionRegistry((state) => state.hydrate);
  const liveStatusByThread = useWorkspaceStructuredSessionStore(
    useShallow((state) => {
      const next: Record<string, UnifiedSessionStatus> = {};
      for (const thread of threads) {
        const live = state.sessions[thread.id];
        if (!live?.activeRunId) continue;
        const activeRun = live.runs.find((item) => item.run.id === live.activeRunId);
        const requests =
          activeRun?.events.filter((event) => event.kind === "approval_request").length ?? 0;
        const decisions =
          activeRun?.events.filter((event) => event.kind === "approval_decision").length ?? 0;
        next[thread.id] = requests > decisions ? "needs_you" : "working";
      }
      return next;
    }),
  );
  const registryStatusByThread = useSessionRegistry(
    useShallow((state) => {
      const next: Record<string, UnifiedSessionStatus> = {};
      for (const thread of threads) {
        const status = state.sessionsById[thread.id]?.status;
        if (status && status !== "idle") next[thread.id] = status;
      }
      return next;
    }),
  );

  useEffect(() => void hydrateSessions(account || "local"), [account, hydrateSessions]);

  const statusByThread = useMemo(() => {
    const map: Record<string, UnifiedSessionStatus> = {};
    for (const thread of threads) {
      map[thread.id] = liveStatusByThread[thread.id] ?? registryStatusByThread[thread.id] ?? "idle";
    }
    return map;
  }, [liveStatusByThread, registryStatusByThread, threads]);

  const threadsByFolder = useMemo(() => {
    const map = new Map<string, BuildThread[]>();
    for (const thread of threads) {
      const list = map.get(thread.folderId) ?? [];
      list.push(thread);
      map.set(thread.folderId, list);
    }
    return map;
  }, [threads]);

  const openThread = (thread: BuildThread) => {
    openWorkPage(buildThreadPath(thread.id), onOpen);
  };

  const startThreadIn = (
    repo: LocalRepositoryEntry,
    mode: BuildCheckoutMode = "local",
    engine?: TerminalAgentId,
  ) => {
    const created = createBuildThread(scope, {
      folderId: repo.id,
      folderPath: repo.path,
      worktreeMode: repo.isGit ? mode : "local",
      engine,
    });
    if (repo.folded) updateLocalRepository(scope, repo.id, { folded: false });
    openThread(created);
  };

  const addFolderElsewhere = async () => {
    const added = await pickWorkspaceDirectory(account, scope, () => {}, true);
    if (added) startThreadIn(added, "local");
  };

  const handleDrop = (event: DragEvent<HTMLDivElement>) => {
    if (!desktop) return;
    const files = Array.from(event.dataTransfer?.files ?? []) as Array<File & { path?: string }>;
    const droppedPaths = files
      .map((file) => file.path?.trim())
      .filter((path): path is string => Boolean(path));
    if (!droppedPaths.length) {
      const text = event.dataTransfer?.getData("text/plain")?.trim();
      if (text && (text.startsWith("/") || text.startsWith("~/"))) droppedPaths.push(text);
    }
    if (!droppedPaths.length) return;
    event.preventDefault();
    void Promise.all(droppedPaths.map((path) => admitLocalFolder(account, scope, path))).then(
      (added) => {
        const first = added.find((entry): entry is LocalRepositoryEntry => Boolean(entry));
        if (first) startThreadIn(first, "local");
      },
    );
  };

  const visitFolder = async (path: string) => {
    try {
      await revealWorktree(account, path);
    } catch (error) {
      notify({ tone: "error", message: failureText(error) });
    }
  };

  const folderRows: WorkbenchRow[] = repos.map((repo) => {
    const folderThreads = threadsByFolder.get(repo.id) ?? [];
    return {
      id: `folder:${repo.id}`,
      title: repo.name,
      icon: null,
      onOpen: () => {
        const latest = folderThreads[0];
        if (latest) openThread(latest);
        else startThreadIn(repo, "local");
      },
      content: (
        <BuildFolderGroup
          scope={scope}
          repo={repo}
          hostTag={hostTagOf(repo.executionHostId, devices)}
          threads={folderThreads}
          activeThreadId={activeThreadId}
          statusByThread={statusByThread}
          onOpenFolder={() => {
            const latest = folderThreads[0];
            if (latest) openThread(latest);
            else startThreadIn(repo, "local");
          }}
          onNewThread={(mode, engine) => startThreadIn(repo, mode, engine)}
          onOpenThread={openThread}
          onSplitThread={(thread, place) =>
            openWorkspaceRouteIn(buildThreadPath(thread.id), place, onOpen)
          }
          onRenameThread={(thread) => dialogsRef.current?.openRename({ kind: "thread", thread })}
          onArchiveThread={(thread) => archiveBuildThread(scope, thread.id)}
          onDeleteThread={(thread) => dialogsRef.current?.openDeleteThread(thread)}
          onShowInFolder={() => void visitFolder(repo.path)}
          onTogglePin={() => updateLocalRepository(scope, repo.id, { pinned: !repo.pinned })}
          onToggleFold={() => updateLocalRepository(scope, repo.id, { folded: !repo.folded })}
          onRenameFolder={() => dialogsRef.current?.openRename({ kind: "folder", repo })}
          onRemoveFolder={() => dialogsRef.current?.openRemoveFolder(repo)}
        />
      ),
    };
  });

  if (shared.rows.length > 0) {
    folderRows.push({
      id: "shared:section",
      title: "Shared",
      icon: null,
      onOpen: () => {},
      content: (
        <section aria-label="Shared" className="flex flex-col pt-2">
          <NavGroupHeading
            name="Shared"
            count={shared.rows.length}
            className="px-(--ui-row-inset) opacity-70"
          />
          <NavList>
            {shared.rows.map((row) => (
              <NavRow
                key={row.id}
                hover="fill"
                current={row.current}
                className="min-w-0 justify-start"
                onClick={row.onOpen}
              >
                {row.icon ? <span className="flex shrink-0">{row.icon}</span> : null}
                <NavRowLabel bright={row.current} className="min-w-0 flex-1">
                  {row.title}
                </NavRowLabel>
                {row.trailingBadge}
              </NavRow>
            ))}
          </NavList>
        </section>
      ),
    });
  }

  const foldersSection: WorkbenchSection = {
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
            icon={FolderPlus}
            label="Add project"
            onSelect={() => dialogsRef.current?.openAdd()}
          />
          <MenuItem
            icon={Server}
            label="Add folder on another computer"
            onSelect={() => void addFolderElsewhere()}
          />
          <MenuItem
            icon={FolderSearch}
            label="Discover nested repos"
            onSelect={() => void discoverNestedRepos(scope, () => {})}
          />
          {sharedHere.available() && spaceWindow().spaceId ? (
            <>
              <MenuSeparator />
              <MenuItem
                icon={Users}
                label="New shared workspace"
                onSelect={() => shareWorkspace()}
              />
            </>
          ) : null}
          {archivedThreads.length > 0 ? (
            <>
              <MenuSeparator />
              <MenuSubmenu label="Archived threads" icon={ArchiveRestore}>
                {archivedThreads.map((item) => (
                  <MenuItem
                    key={item.id}
                    label={item.title}
                    onSelect={() => {
                      restoreBuildThread(scope, item.id);
                      openThread(item);
                    }}
                  />
                ))}
              </MenuSubmenu>
            </>
          ) : null}
          <ArchivedSharedMenu archived={shared.archived} onOpen={onOpen} />
        </DropdownMenuContent>
      </DropdownMenu>
    ),
    empty: (
      <div className="flex flex-col gap-3 px-2 py-4">
        <Text size="meta" tone="muted" wrap>
          Add a project to start building with agents.
        </Text>
        {desktop ? (
          <ButtonStack>
            <Button
              variant="secondary"
              icon={FolderPlus}
              onClick={() => dialogsRef.current?.openAdd()}
            >
              Add project
            </Button>
          </ButtonStack>
        ) : null}
      </div>
    ),
    rows: folderRows,
  };

  return (
    <div
      data-slot="build-sidebar"
      className="flex min-h-0 flex-1 flex-col"
      onDragOver={(event) => {
        if (desktop && event.dataTransfer?.types?.includes("Files")) event.preventDefault();
      }}
      onDrop={handleDrop}
    >
      <SharedWorkspaceDialogs account={account} scope={scope} onOpen={onOpen} />
      <BuildSidebarDialogs
        ref={dialogsRef}
        account={account}
        scope={scope}
        onAdded={(added) => startThreadIn(added, "local")}
      />
      <WorkSidebarList workspaces={foldersSection} />
    </div>
  );
}
