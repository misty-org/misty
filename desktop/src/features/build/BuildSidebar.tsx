import { useCallback, useEffect, useRef, useState } from "react";
import { NavGroupHeading, Text, type WorkbenchRow, type WorkbenchSection } from "@misty-ui/desktop";
import { activeLayoutView, useWorkspaceStore, type WorkspaceView } from "@app/windows";
import type { TerminalAgentId } from "@features/agents";
import { useWindowSpace } from "@features/spaces";
import { hasTauriInternals } from "@shared/platform/tauri";
import { useBotsSidebarSection } from "@features/bots/BotsSidebar";
import { openWorkPage, openWorkspaceRouteIn, type OpenPlace } from "@app/shell/spaceNavigation";
import {
  buildThreadPath,
  buildThreadRouteId,
  resolveBuildThreadHostState,
  restoreBuildThread,
  type BuildCheckoutMode,
  type BuildThread,
} from "./buildThreads";
import { startDefaultBuildThread } from "./startDefaultThread";
import {
  archiveChats,
  CHAT_STATES,
  ChatSelectionBar,
  ChatSelectionContext,
  chatStateReason,
  StateGroups,
  useChatSelection,
} from "./list";
import { BuildSidebarDialogs, type BuildSidebarDialogsHandle } from "./BuildSidebarDialogs";
import { BuildFolderGroup } from "./BuildFolderGroup";
import { updateLocalRepository, type LocalRepositoryEntry } from "./repositoryRegistry";
import {
  sharedBuildChatPath,
  sharedBuildChatRouteId,
  useIncomingSpaceTransfers,
  useSharedBuildChats,
  useSharedRows,
} from "./shared";
import { SwarmList } from "./swarm/SwarmList";
import { WorkSidebarList } from "@features/agents/work/WorkSidebarList";
import { toExecutionHostId } from "./workspaces/elsewhere/deviceHandoff";
import { pickWorkspaceDirectory } from "./workspacesHelpers";
import { useSidebarThreads } from "./useSidebarThreads";
import { useOpenSidebarThread, useThreadChildrenFold } from "./useOpenSidebarThread";
import { BuildPinnedThreads } from "./BuildPinnedThreads";
import {
  admitDroppedFolders,
  BuildSidebarOverlays,
  hostTagOf,
  SharedWithMeChats,
  SharedWorkspaceRows,
  UnclonedSpaceProjects,
  visitLocalFolder,
} from "./BuildSharedSections";
import { useBuildProjectLinks } from "./linkedProjects";
import { SidebarMigrationCard } from "@features/account/migrations";
import { discoverAgentProjects } from "@api/native/sessionImport";
import { BuildSidebarTools, BuildSidebarEmpty } from "./BuildSidebarTools";
import { OtherComputers } from "./BuildRemoteFolderGroup";

export function BuildSidebar({
  account,
  scope,
  onOpen,
}: {
  account: string;
  scope: string;
  onOpen(view: WorkspaceView): void;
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
  ) => openThread(startDefaultBuildThread({ account, scope, repo, mode, engine }));
  const addFolderElsewhere = async () => {
    const added = await pickWorkspaceDirectory(account, scope, () => {}, true);
    if (added) startThreadIn(added, "local");
  };

  const [startFrom, setStartFrom] = useState<LocalRepositoryEntry>();
  const [issueFor, setIssueFor] = useState<LocalRepositoryEntry>();
  const [passiveProjectCount, setPassiveProjectCount] = useState(0);

  useEffect(() => {
    if (!desktop || !account || account === "local") return;
    let active = true;
    void discoverAgentProjects({ account })
      .then((res) => {
        if (active) setPassiveProjectCount(res.passiveCount);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [account, desktop, repos.length]);

  const bots = useBotsSidebarSection({ account, onOpen });
  const {
    activeSpaceProjects,
    links: projectLinks,
    linkSpaceProject,
  } = useBuildProjectLinks({
    scope,
    repos,
    spaceId: windowSpace?.id,
    sharedWorkspaces: shared.active,
    sharedRows: shared.rows,
  });

  // The same between renders, so a row is drawn again only when its own chat changed.
  const splitThread = useCallback(
    (thread: BuildThread, place: OpenPlace) =>
      openWorkspaceRouteIn(buildThreadPath(thread.id), place, onOpen),
    [onOpen],
  );
  const renameThread = useCallback(
    (thread: BuildThread) => dialogsRef.current?.openRename({ kind: "thread", thread }),
    [],
  );
  const archiveThread = useCallback(
    (thread: BuildThread) => archiveChats(scope, [thread]),
    [scope],
  );
  const deleteThread = useCallback(
    (thread: BuildThread) => dialogsRef.current?.openDeleteThread(thread),
    [],
  );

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
          onArchiveThread={archiveThread}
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
            onArchiveThread={archiveThread}
            onDeleteThread={deleteThread}
            onShowInFolder={() => void visitLocalFolder(account, repo.path)}
            onStartFromPullRequest={() => setStartFrom(repo)}
            onStartFromIssue={() => setIssueFor(repo)}
            onTogglePin={() => updateLocalRepository(scope, repo.id, { pinned: !repo.pinned })}
            onToggleFold={() => updateLocalRepository(scope, repo.id, { folded: !repo.folded })}
            onRenameFolder={() => dialogsRef.current?.openRename({ kind: "folder", repo })}
            onRemoveFolder={() => dialogsRef.current?.openRemoveFolder(repo)}
            sharedRows={projectLinks.sharedRowsByRepoId[repo.id]}
            linkedSpaceProjects={projectLinks.linkedByRepoId[repo.id]}
            allSpaceProjects={activeSpaceProjects}
            onLinkSpaceProject={
              windowSpace?.id ? (projectId) => linkSpaceProject(repo, projectId) : undefined
            }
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
          onArchiveThread={archiveThread}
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

  if (projectLinks.unmatchedSharedRows.length > 0 || incomingTransfers.length > 0) {
    folderRows.push({
      id: "shared:section",
      title: "Shared",
      icon: null,
      onOpen: () => {},
      content: (
        <SharedWorkspaceRows
          account={account}
          space={windowSpace}
          rows={[...projectLinks.unmatchedSharedRows]}
          transfers={incomingTransfers}
          onReload={reloadIncomingTransfers}
          onOpen={onOpen}
        />
      ),
    });
  }

  if (
    view.group === "folder" &&
    desktop &&
    windowSpace &&
    projectLinks.unclonedSpaceProjects.length > 0
  ) {
    folderRows.push({
      id: `space-projects:${windowSpace.id}`,
      title: windowSpace.name,
      icon: null,
      onOpen: () => {},
      content: (
        <UnclonedSpaceProjects
          account={account}
          scope={scope}
          spaceId={windowSpace.id}
          spaceName={windowSpace.name}
          projects={projectLinks.unclonedSpaceProjects}
          onCloned={(added) => startThreadIn(added, "local")}
        />
      ),
    });
  }

  const foldersSection: WorkbenchSection = {
    id: "workspaces",
    title: view.group === "state" ? "Threads" : "Projects",
    // Its rows also hold pinned threads and other groups, so only the projects are counted.
    count: view.group === "folder" ? repos.length : null,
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
      onDrop={(event) => {
        if (desktop)
          admitDroppedFolders(event, account, scope, (repo) => startThreadIn(repo, "local"));
      }}
    >
      <BuildSidebarOverlays
        account={account}
        scope={scope}
        startFrom={startFrom}
        issueFor={issueFor}
        onCloseStartFrom={() => setStartFrom(undefined)}
        onCloseIssueFor={() => setIssueFor(undefined)}
        onStartedThread={openThread}
        onOpen={onOpen}
      />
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
        <WorkSidebarList workspaces={foldersSection} bots={bots.section} />
        {bots.dialogs}
        <SidebarMigrationCard
          surface="agents"
          badge={passiveProjectCount > 0 ? `${passiveProjectCount} found` : undefined}
        />
      </ChatSelectionContext.Provider>
    </div>
  );
}
