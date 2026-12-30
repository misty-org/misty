import { type DragEvent, useRef, useState } from "react";
import { NavGroupHeading, Text, notify, type WorkbenchRow, type WorkbenchSection } from "@misty/ui";
import { activeLayoutView, useWorkspaceStore, type WorkspaceView } from "@/features/app-windows";
import type { TerminalAgentId } from "@/features/agents";
import { useWindowSpace } from "@/features/spaces";
import { lazyPart } from "@/shared/lib/LazyPart";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  openWorkPage,
  openWorkspaceRouteIn,
  type OpenPlace,
} from "@/desktop/shell/DesktopLayout/navbar/space_navigation";
import {
  buildThreadPath,
  buildThreadRouteId,
  createBuildThread,
  resolveBuildThreadHostState,
  restoreBuildThread,
  type BuildCheckoutMode,
  type BuildThread,
} from "./build_threads";
import { archiveChats } from "./list/ArchiveChat";
import { CHAT_STATES, chatStateReason } from "./list/chat_state";
import { ChatSelectionBar, ChatSelectionContext, useChatSelection } from "./list/Selection";
import { StateGroups } from "./list/StateGroups";
import { BuildSidebarDialogs, type BuildSidebarDialogsHandle } from "./BuildSidebarDialogs";
import { BuildFolderGroup } from "./BuildFolderGroup";
import { StartFromIssue } from "./review/StartFromIssue";
import { StartFromPullRequestDialog } from "./review/StartFromPullRequestDialog";
import { updateLocalRepository, type LocalRepositoryEntry } from "./repository_registry";
import { admitLocalFolder } from "./RepositoryTreeSection";
import { useSharedRows } from "./shared/SharedRows";
import { useIncomingSpaceTransfers } from "./shared/SharedTransferBanner";
import {
  sharedBuildChatPath,
  sharedBuildChatRouteId,
  useSharedBuildChats,
} from "./shared/shared_build_chat_store";
import { SwarmList } from "./swarm/SwarmList";
import { WorkSidebarList } from "./WorkSidebarList";
import { toExecutionHostId } from "./workspaces/elsewhere/device_handoff";
import { pickWorkspaceDirectory } from "./workspaces_helpers";
import { failureText, revealWorktree } from "./worktrees";
import { useSidebarThreads } from "./use_sidebar_threads";
import { useOpenSidebarThread, useThreadChildrenFold } from "./use_open_sidebar_thread";
import { BuildPinnedThreads } from "./BuildPinnedThreads";
import { SharedWithMeChats, SharedWorkspaceRows } from "./BuildSharedSections";
import { BuildSidebarTools, BuildSidebarEmpty } from "./BuildSidebarTools";
import { OtherComputers } from "./BuildRemoteFolderGroup";

const SharedWorkspaceDialogs = lazyPart(() =>
  import("./shared/SharedWorkspaceDialogs").then((module) => module.SharedWorkspaceDialogs),
);
const RemoteFolderDialog = lazyPart(() =>
  import("./workspaces/RemoteFolderDialog").then((m) => m.RemoteFolderDialog),
);

type Open = (view: WorkspaceView) => void;

function hostTagOf(hostId: string, devices: readonly { id: string; name: string }[]) {
  if (hostId === "local") return undefined;
  const id = hostId.slice(hostId.indexOf(":") + 1);
  if (hostId.startsWith("ssh:")) return id;
  return devices.find((device) => device.id === id)?.name || "Remote";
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
  const activeSharedBuildChatId = sharedBuildChatRouteId(currentRoute);
  const windowSpace = useWindowSpace();
  const shared = useSharedRows(windowSpace, currentRoute, onOpen);
  const { transfers: incomingTransfers, reload: reloadIncomingTransfers } =
    useIncomingSpaceTransfers(windowSpace?.id);
  const { chats: sharedWithMe } = useSharedBuildChats(
    account,
    Boolean(account && account !== "local"),
  );
  const dialogsRef = useRef<BuildSidebarDialogsHandle | null>(null);
  const {
    combinedDevices,
    currentDeviceId,
    repos,
    view,
    swarms,
    unarchivedThreads,
    threads,
    archivedThreads,
    pinnedThreads,
    pinnedNodes,
    serverConversations,
    statusByThread,
    signs,
    stateNow,
    stateByThread,
    hostStateByThread,
    threadsByFolder,
    threadTreesByFolder,
    remoteGroups,
    isThreadOffline,
    threadOfflineName,
  } = useSidebarThreads(account, scope, activeThreadId);
  const { selection, start: startSelecting, end: endSelecting } = useChatSelection();
  const { openThread, openChildNode } = useOpenSidebarThread({
    scope,
    hostStateByThread,
    serverConversations,
    onOpen,
  });
  const { isThreadChildrenOpen, toggleThreadChildren } = useThreadChildrenFold(scope);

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

  const [startFrom, setStartFrom] = useState<LocalRepositoryEntry>();
  const [issueFor, setIssueFor] = useState<LocalRepositoryEntry>();

  const splitThread = (thread: BuildThread, place: OpenPlace) =>
    openWorkspaceRouteIn(buildThreadPath(thread.id), place, onOpen);
  const renameThread = (thread: BuildThread) =>
    dialogsRef.current?.openRename({ kind: "thread", thread });
  const deleteThread = (thread: BuildThread) => dialogsRef.current?.openDeleteThread(thread);

  const folderRows: WorkbenchRow[] = [];
  if (pinnedThreads.length > 0) {
    folderRows.push({
      id: "pinned:section",
      title: "Pinned",
      icon: null,
      onOpen: () => {
        if (pinnedThreads[0]) openThread(pinnedThreads[0]);
      },
      content: (
        <BuildPinnedThreads
          scope={scope}
          threads={pinnedThreads}
          nodes={pinnedNodes}
          repos={repos}
          activeThreadId={activeThreadId}
          statusByThread={statusByThread}
          isThreadOffline={isThreadOffline}
          threadOfflineName={threadOfflineName}
          isChildrenOpen={isThreadChildrenOpen}
          onToggleChildren={toggleThreadChildren}
          onOpenThread={openThread}
          onOpenChildNode={openChildNode}
          onSplitThread={splitThread}
          onRenameThread={renameThread}
          onDeleteThread={deleteThread}
        />
      ),
    });
  }

  if (view.group === "state") {
    const reasons = new Map(signs.map((sign) => [sign.id, chatStateReason(sign)]));
    const folderNames = new Map(repos.map((repo) => [repo.id, repo.name]));
    const listed = [...threads.filter((thread) => !thread.pinned), ...archivedThreads];
    if (listed.length > 0) {
      folderRows.push({
        id: "states:section",
        title: "Chats by state",
        icon: null,
        onOpen: () => {},
        content: (
          <StateGroups
            scope={scope}
            folded={view.folded}
            groups={CHAT_STATES.map((state) => ({
              state,
              threads: listed.filter(
                (thread) => (stateByThread[thread.id] ?? stateNow[thread.id]) === state,
              ),
            }))}
            activeThreadId={activeThreadId}
            statusByThread={statusByThread}
            subtitle={(thread) =>
              reasons.get(thread.id) ?? folderNames.get(thread.folderId) ?? thread.folderName
            }
            isOffline={isThreadOffline}
            offlineName={threadOfflineName}
            onOpen={openThread}
            onSplit={splitThread}
            onRename={renameThread}
            onArchive={(thread) =>
              thread.archived ? restoreBuildThread(scope, thread.id) : archiveChats(scope, [thread])
            }
            onDelete={deleteThread}
          />
        ),
      });
    }
  }

  // A swarm's chats have their parent's ID and the origin `swarm`. A row for the whole swarm goes in front of these.
  if (swarms.length > 0) {
    folderRows.push({
      id: "swarms:section",
      title: "Swarms",
      icon: null,
      onOpen: () => {},
      content: <SwarmList swarms={swarms} threads={unarchivedThreads} onOpen={openThread} />,
    });
  }
  const folders = view.group === "folder" ? repos : [];
  // Without a group above them, the list's own heading already stands over the projects.
  if (folders.length > 0 && folderRows.length > 0) {
    folderRows.push({
      id: "projects:heading",
      title: "Projects",
      icon: null,
      onOpen: () => {},
      content: <NavGroupHeading name="Projects" className="px-(--ui-row-inset) opacity-70" />,
    });
  }
  folderRows.push(
    ...folders.map((repo) => {
      const folderThreads = threadsByFolder.get(repo.id) ?? [];
      const folderTree = threadTreesByFolder.get(repo.id) ?? [];
      const repoHostOffline =
        repo.executionHostId.startsWith("device:") &&
        resolveBuildThreadHostState(
          { hostDeviceId: repo.executionHostId, checkoutPath: repo.path },
          currentDeviceId,
          combinedDevices,
        ).offline;
      const subtitleForThread = (thread: BuildThread): string | undefined => {
        if (!thread.deviceId) return undefined;
        const threadHost = toExecutionHostId(thread.deviceId, currentDeviceId);
        const repoHost = toExecutionHostId(repo.executionHostId, currentDeviceId);
        if (threadHost === repoHost) return undefined;
        return thread.deviceName || hostTagOf(threadHost, combinedDevices) || "This computer";
      };
      return {
        id: `folder:${repo.id}`,
        title: repo.name,
        icon: null,
        onOpen: () => {
          const latest = folderTree[0]?.thread ?? folderThreads[0];
          if (latest) openThread(latest);
          else startThreadIn(repo, "local");
        },
        content: (
          <BuildFolderGroup
            scope={scope}
            repo={repo}
            hostTag={hostTagOf(repo.executionHostId, combinedDevices)}
            hostOffline={repoHostOffline}
            threads={folderThreads}
            threadTree={folderTree}
            activeThreadId={activeThreadId}
            statusByThread={statusByThread}
            threadSubtitle={subtitleForThread}
            isThreadOffline={isThreadOffline}
            threadOfflineName={threadOfflineName}
            isThreadChildrenOpen={isThreadChildrenOpen}
            onToggleThreadChildren={toggleThreadChildren}
            onOpenFolder={() => {
              const latest = folderTree[0]?.thread ?? folderThreads[0];
              if (latest) openThread(latest);
              else startThreadIn(repo, "local");
            }}
            onNewThread={(mode, engine) => startThreadIn(repo, mode, engine)}
            onOpenThread={openThread}
            onOpenChildNode={(node) => openChildNode(repo, node)}
            onSplitThread={splitThread}
            onRenameThread={renameThread}
            onArchiveThread={(thread) => archiveChats(scope, [thread])}
            onDeleteThread={deleteThread}
            onShowInFolder={() => void visitFolder(repo.path)}
            onStartFromPullRequest={() => setStartFrom(repo)}
            onStartFromIssue={() => setIssueFor(repo)}
            onTogglePin={() => updateLocalRepository(scope, repo.id, { pinned: !repo.pinned })}
            onToggleFold={() => updateLocalRepository(scope, repo.id, { folded: !repo.folded })}
            onRenameFolder={() => dialogsRef.current?.openRename({ kind: "folder", repo })}
            onRemoveFolder={() => dialogsRef.current?.openRemoveFolder(repo)}
          />
        ),
      };
    }),
  );

  if (view.group === "folder" && remoteGroups.length > 0) {
    folderRows.push({
      id: "remote-computers:section",
      title: "Other computers",
      icon: null,
      onOpen: () => {},
      content: (
        <OtherComputers
          groups={remoteGroups}
          activeThreadId={activeThreadId}
          statusByThread={statusByThread}
          onOpenThread={openThread}
          onSplitThread={splitThread}
          onRenameThread={renameThread}
          onArchiveThread={(thread) => archiveChats(scope, [thread])}
          onDeleteThread={deleteThread}
        />
      ),
    });
  }

  if (sharedWithMe.length > 0) {
    folderRows.push({
      id: "shared-with-me:section",
      title: "Shared with me",
      icon: null,
      onOpen: () => {},
      content: (
        <SharedWithMeChats
          chats={sharedWithMe}
          activeId={activeSharedBuildChatId}
          onOpen={(id) => openWorkPage(sharedBuildChatPath(id), onOpen)}
        />
      ),
    });
  }

  if (shared.rows.length > 0 || incomingTransfers.length > 0) {
    folderRows.push({
      id: "shared:section",
      title: "Shared",
      icon: null,
      onOpen: () => {},
      content: (
        <SharedWorkspaceRows
          account={account}
          space={windowSpace}
          rows={shared.rows}
          transfers={incomingTransfers}
          onReload={reloadIncomingTransfers}
          onOpen={onOpen}
        />
      ),
    });
  }

  const foldersSection: WorkbenchSection = {
    id: "workspaces",
    title: "Threads",
    counted: false,
    tools: (
      <BuildSidebarTools
        scope={scope}
        view={view}
        archivedThreads={archivedThreads}
        archivedShared={shared.archived}
        onAddProject={() => dialogsRef.current?.openAdd()}
        onAddFolderElsewhere={() => void addFolderElsewhere()}
        onSelectChats={startSelecting}
        onOpenThread={openThread}
        onOpen={onOpen}
      />
    ),
    empty:
      view.group === "state" && repos.length > 0 ? (
        <Text size="meta" tone="muted" className="px-2 py-4" wrap>
          No chats yet.
        </Text>
      ) : (
        <BuildSidebarEmpty
          onAddProject={desktop ? () => dialogsRef.current?.openAdd() : undefined}
        />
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
      <RemoteFolderDialog account={account} />
      {startFrom ? (
        <StartFromPullRequestDialog
          open
          account={account}
          scope={scope}
          repo={startFrom}
          onClose={() => setStartFrom(undefined)}
          onStarted={openThread}
        />
      ) : null}
      {issueFor ? (
        <StartFromIssue
          account={account}
          scope={scope}
          folder={issueFor.path}
          onClose={() => setIssueFor(undefined)}
        />
      ) : null}
      <BuildSidebarDialogs
        ref={dialogsRef}
        account={account}
        scope={scope}
        onAdded={(added) => startThreadIn(added, "local")}
      />
      <ChatSelectionContext.Provider value={selection}>
        {selection ? (
          <ChatSelectionBar
            scope={scope}
            threads={threads}
            selection={selection}
            onOpen={openThread}
            onEnd={endSelecting}
          />
        ) : null}
        <WorkSidebarList workspaces={foldersSection} />
      </ChatSelectionContext.Provider>
    </div>
  );
}
