import { useCallback, useEffect, useMemo, useRef } from "react";
import { GitGraph, SquareTerminal } from "lucide-react";
import {
  EditorDockLayout,
  EmptyState,
  PaneLoading,
  notify,
  type EditorDockBlock,
  type WorkspaceEntry,
} from "@misty/ui";
import { BrowserPane } from "@/features/agents";
import { ToolHostContext } from "@/features/agents/tool_host";
import { SimulatorSection } from "@/features/devices/hub";
import {
  EditorHistoryBlock,
  EditorProblemsBlock,
  EditorRemoteBanner,
  blockSideOf,
  createProjectAccess,
  resolveProjectTarget,
  useEditorWorkspaceLayout,
  useRemoteTargetHealth,
  type EditorBlockId,
} from "@/features/editor";
import { useWorkspaceViewFocused, useWorkspaceViewShown } from "@/features/app-windows";
import { type Space } from "@/features/spaces";
import { browserAvailable } from "@/shared/platform/os";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  requestWorkspace,
  updateLocalWorkspace,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/catalog";
import { useExecutionHostId } from "@/desktop/shell/DesktopLayout/workbench/workspaces/execution_host_terminal";
import { createTerminalDock } from "@/desktop/shell/DesktopLayout/workbench/workspaces/RetainedTerminals";
import { useWorkspaceSessions } from "@/desktop/shell/DesktopLayout/workbench/workspaces/use_workspace_sessions";
import {
  leaveWorkspaceSession,
  useWorkspaceSession,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_session_view";
import { sessionKey } from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_sessions";
import { useWorkspaceShells } from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_terminals";
import { RunningSessions } from "@/desktop/shell/DesktopLayout/workbench/workspaces/RunningSessions";
import { useWorkspacePreview } from "@/desktop/shell/DesktopLayout/workbench/workspaces/WorkspacePreview";
import { WorkspaceRecovery } from "@/desktop/shell/DesktopLayout/workbench/workspaces/WorkspaceRecovery";
import { WorkspaceChangesPane } from "@/desktop/shell/DesktopLayout/workbench/workspaces/WorkspaceChangesPane";
import { UnlinkedFolder } from "@/desktop/shell/DesktopLayout/workbench/workspaces/WorkspaceFilesPane";
import { hasPendingEditsIn } from "@/desktop/shell/DesktopLayout/workbench/workspaces/files/pending_edits";
import { useFileCommands } from "@/desktop/shell/DesktopLayout/workbench/workspaces/files/use_file_commands";
import { useWorkspaceFileState } from "@/desktop/shell/DesktopLayout/workbench/workspaces/files/use_workspace_file_state";
import { useWorkspaceFileTarget } from "@/desktop/shell/DesktopLayout/workbench/workspaces/files/workspace_file_target";
import { WorkspaceFileTreeBlock } from "@/desktop/shell/DesktopLayout/workbench/workspaces/files/WorkspaceFileTreeBlock";
import { EditorAgentBlock } from "./EditorAgentBlock";
import { EditorBodyAux } from "./EditorBodyAux";
import { EditorBrowserHeader } from "./EditorBrowserHeader";
import { EditorCenterCode } from "./EditorCenterCode";
import { EditorTerminalHeader } from "./EditorTerminalHeader";
import { EDITOR_BLOCK_META, EditorToolbarMenu } from "./EditorToolbarMenu";
import { useEditorReviewTabs } from "./use_editor_review_tabs";
import { useEditorShortcuts } from "./use_editor_shortcuts";
import { useWaitingSaves } from "./use_waiting_saves";
import { useEditorTerminals } from "./use_editor_terminals";
import { agentTerminalIds, useEditorTerminalTool } from "./use_editor_terminal_tool";
import { useEditorChat } from "./use_editor_chat";
import { useEditorFolder } from "./use_editor_folder";

export function EditorBody({
  entry,
  entries,
  scope,
  space,
  tabId,
}: {
  tabId?: string;
  entry: WorkspaceEntry;
  entries: readonly WorkspaceEntry[];
  scope: string;
  space?: Space;
}) {
  const { account, project, bound, checkout, verified } = useEditorFolder(scope, entry, space);

  const {
    layout,
    activePreset,
    moveBlock,
    closeBlock,
    showBlock,
    toggleBlock,
    applyPreset,
    setSizes,
    resetLayout,
    toggleSplitCode,
  } = useEditorWorkspaceLayout(scope, entry.id);

  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const explorer = useWorkspaceFileTarget(
    scope,
    entry.id,
    account,
    verified.folder?.path,
    tabId,
    (action) => {
      if (action === "review") {
        if (!verified.folder?.git) {
          notify({ message: "Link a Git checkout to review changes." });
          return;
        }
        showBlock("changes");
      } else {
        showBlock("agent");
        leaveWorkspaceSession(scope, entry.id, true);
        requestAnimationFrame(() => textareaRef.current?.focus());
      }
    },
  );
  useEffect(() => {
    if (verified.folder && !explorer.request) explorer.browse();
  }, [verified.folder, explorer]);

  const shown = useWorkspaceViewShown();
  const focused = useWorkspaceViewFocused();
  const key = sessionKey(scope, entry.id);
  const { sessions, error, refresh, stop } = useWorkspaceSessions(scope, key);
  const session = useWorkspaceSession(scope, entry.id);
  const shells = useWorkspaceShells(scope, entry.id);
  const folder = verified.folder?.path ?? checkout;
  const executionHost = useExecutionHostId(scope, folder);
  const dock = useMemo(createTerminalDock, []);
  const reviewTabs = useEditorReviewTabs();

  const projectTarget = useMemo(
    () => (folder ? resolveProjectTarget(executionHost, account, folder) : undefined),
    [account, executionHost, folder],
  );
  const projectAccess = useMemo(
    () => (projectTarget ? createProjectAccess(projectTarget) : undefined),
    [projectTarget],
  );
  const remoteHealth = useRemoteTargetHealth(projectTarget);

  const terminals = useEditorTerminals({
    scope,
    workspaceId: entry.id,
    account,
    key,
    checkout,
    bound,
    verifiedFolder: Boolean(verified.folder),
    executionHost,
    shells,
    refreshSessions: refresh,
    showTerminalBlock: useCallback(() => showBlock("terminal"), [showBlock]),
    closeTerminalBlock: useCallback(() => closeBlock("terminal"), [closeBlock]),
  });

  const commandsRef = useFileCommands(
    explorer,
    !!verified.folder?.git,
    !shown || terminals.busy || verified.busy,
    () => toggleBlock("simulator"),
    () => showBlock("files"),
  );

  const live = session && hasTauriInternals() ? session : undefined;
  const { launcher, chats, conversationId, toolHost, prompts } = useEditorChat({
    scope,
    entry,
    account,
    sessionsKey: key,
    folder: verified.folder?.path,
    live,
    target: session?.target,
    areas: layout.areas,
    shown,
    focused,
    showBlock,
    textareaRef,
  });
  // A running project page an agent opens is shown in the Browser block.
  const preview = useWorkspacePreview(
    scope,
    entry.id,
    explorer.viewId,
    shown ? verified.folder?.path : undefined,
    () => showBlock("terminal"),
    { account, entries },
  );
  const previewing = Boolean(preview.surface);
  useEffect(() => {
    if (previewing) showBlock("browser");
  }, [previewing, showBlock]);

  const editWorkspace = () => requestWorkspace.run(scope, { kind: "edit", id: entry.id } as const);
  const noFolder = (what: string) => (
    <UnlinkedFolder what={what} checking={verified.busy} onEdit={editWorkspace} />
  );

  const fileRoot = explorer.request?.root ?? verified.folder?.path ?? "";
  const fileViewId = explorer.viewId ?? tabId ?? `editor:${entry.id}`;
  const fileState = useWorkspaceFileState({
    scope,
    workspaceId: entry.id,
    viewId: fileViewId,
    account,
    root: fileRoot,
    memory: explorer.history?.memory,
    history: explorer.history,
    target: explorer.request?.target,
  });
  // A file opened from a link or a search is meant to be seen, even behind a diff.
  const { setActiveId: showReviewTab } = reviewTabs;
  const requested = explorer.request?.target;
  useEffect(() => {
    if (requested) showReviewTab(null);
  }, [requested, showReviewTab]);
  const onShortcut = useEditorShortcuts({
    focused,
    toggleBlock,
    quickOpen: fileState.quickOpen,
  });
  const { history } = explorer;
  const rememberFile = useCallback((path: string) => history?.remember(path), [history]);

  const terminalTool = useEditorTerminalTool({
    scope,
    workspaceId: entry.id,
    folder,
    linked: Boolean(verified.folder),
    dock,
    shells,
    live,
    terminals,
    waiting: verified.busy || terminals.busy,
    onCloseAgent: useCallback(() => closeBlock("terminal"), [closeBlock]),
  });
  const terminalHeader = terminalTool?.tabs ? (
    <EditorTerminalHeader tool={terminalTool} />
  ) : undefined;

  const activeCommitSha = reviewTabs.activeId?.startsWith("commit:")
    ? reviewTabs.activeId.slice("commit:".length)
    : undefined;

  const showRunningSessions =
    shown &&
    sessions.length > 0 &&
    (!live ||
      sessions.length > 1 ||
      sessions.some((item) => item.binding === "unbound" || item.binding === "pending"));
  const overview = showRunningSessions ? (
    <RunningSessions
      sessions={sessions}
      busy={terminals.busy}
      onRefresh={() => void refresh()}
      onResume={(item) => void terminals.launch(item)}
      onStop={async (item) => {
        await stop(item);
        updateLocalWorkspace(scope, entry.id, { lastActivityAt: Date.now() });
      }}
    />
  ) : undefined;
  const unsavedElsewhere = !verified.busy && explorer.unavailable.length > 0;

  const blocks: Partial<Record<EditorBlockId, EditorDockBlock<EditorBlockId>>> = {
    files: {
      id: "files",
      ...EDITOR_BLOCK_META.files,
      content:
        verified.folder && fileRoot ? (
          explorer.history ? (
            <WorkspaceFileTreeBlock
              state={fileState}
              name={entry.name}
              root={fileRoot}
              commandsRef={commandsRef}
              onOpen={(relative) => {
                reviewTabs.setActiveId(null);
                fileState.openInSplit({ relative });
              }}
            />
          ) : (
            <PaneLoading label="Restore workspace files" />
          )
        ) : (
          noFolder("files")
        ),
    },
    changes: {
      id: "changes",
      ...EDITOR_BLOCK_META.changes,
      content:
        checkout && verified.folder ? (
          <WorkspaceChangesPane
            checkout={checkout}
            folder={verified.folder}
            project={project}
            spaceId={space?.id}
            account={account}
            stacked
            listOnly
            onOpenFileDiff={reviewTabs.openFileDiff}
            onOpenHistory={() => showBlock("history")}
          />
        ) : (
          noFolder("changes")
        ),
    },
    history: {
      id: "history",
      ...EDITOR_BLOCK_META.history,
      content:
        checkout && verified.folder?.git && projectAccess ? (
          <EditorHistoryBlock
            access={projectAccess}
            root={checkout}
            selectedSha={activeCommitSha}
            onSelectCommit={reviewTabs.openCommitDiff}
            onOpenGitManager={(tab, ref) => reviewTabs.openGitManager(tab, ref)}
            hasPendingEdits={() => hasPendingEditsIn(checkout)}
            onExplainCommit={prompts.explainCommit}
            onCreateBranchFromCommit={(sha) => reviewTabs.openGitManager("branches", sha)}
            onCreateTagFromCommit={(sha) => reviewTabs.openGitManager("tags", sha)}
          />
        ) : (
          <EmptyState icon={GitGraph} title="This folder isn’t a Git checkout" />
        ),
    },
    problems: {
      id: "problems",
      ...EDITOR_BLOCK_META.problems,
      content: projectTarget ? (
        <EditorProblemsBlock
          target={projectTarget}
          onSelectLocation={(relative, line, column) => {
            reviewTabs.setActiveId(null);
            fileState.openInSplit({ relative, line, column }, "primary");
          }}
        />
      ) : (
        noFolder("problems")
      ),
    },
    terminal: {
      id: "terminal",
      ...EDITOR_BLOCK_META.terminal,
      header: terminalHeader,
      content: terminalTool ? (
        terminalTool.render()
      ) : (
        <EmptyState icon={SquareTerminal} title="Terminal is available in the desktop app" />
      ),
    },
    ...(browserAvailable()
      ? {
          browser: {
            id: "browser" as const,
            ...EDITOR_BLOCK_META.browser,
            header: preview.surface ? undefined : (
              <EditorBrowserHeader
                conversationId={conversationId}
                onEmpty={() => closeBlock("browser")}
              />
            ),
            content: preview.surface ?? <BrowserPane conversationId={conversationId} />,
          },
        }
      : {}),
    ...(hasTauriInternals()
      ? {
          simulator: {
            id: "simulator" as const,
            ...EDITOR_BLOCK_META.simulator,
            content: (
              <SimulatorSection simulator={{ workspaceName: entry.name, active: focused }} />
            ),
          },
        }
      : {}),
    agent: {
      id: "agent",
      ...EDITOR_BLOCK_META.agent,
      content: (
        <ToolHostContext value={toolHost}>
          <EditorAgentBlock
            scope={scope}
            account={account}
            space={space}
            entry={entry}
            folder={verified.folder}
            verifiedBusy={verified.busy}
            sessions={sessions}
            live={live}
            chats={chats}
            launcher={launcher}
            textareaRef={textareaRef}
            busy={terminals.busy}
            overview={overview}
            onLaunchSession={(item) => void terminals.launch(item)}
            onEditWorkspace={editWorkspace}
          />
        </ToolHostContext>
      ),
    },
  };

  const terminalVisible = Boolean(blockSideOf(layout.areas, "terminal"));
  const killingShell = shells.items.find((item) => item.id === terminals.killing);
  const toolbarMenu = (
    <EditorToolbarMenu
      entry={entry}
      entries={entries}
      areas={layout.areas}
      activePreset={activePreset}
      onToggleBlock={toggleBlock}
      onApplyPreset={applyPreset}
      onResetLayout={resetLayout}
    />
  );

  const centerCode = (
    <EditorCenterCode
      hasFolder={Boolean(verified.folder && fileRoot)}
      fileState={fileState}
      onRead={rememberFile}
      split={layout.splitCode}
      onToggleSplit={toggleSplitCode}
      toolbarMenu={toolbarMenu}
      reviewTabs={reviewTabs.tabs}
      activeReviewId={reviewTabs.activeId}
      onSelectReviewTab={reviewTabs.setActiveId}
      onCloseReviewTab={reviewTabs.closeReviewTab}
      onAskSelection={prompts.askSelection}
      onInlineEditFallback={prompts.inlineEditFallback}
      projectTarget={projectTarget}
      projectAccess={projectAccess}
      onOpenCommitBySha={reviewTabs.openCommitBySha}
      onExplainCommit={prompts.explainCommit}
      unlinkedFallback={noFolder("files")}
    />
  );

  useWaitingSaves(remoteHealth, fileState);

  return (
    <div
      className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden"
      onKeyDownCapture={onShortcut}
    >
      <EditorRemoteBanner
        target={projectTarget}
        health={remoteHealth}
        waitingDraftCount={fileState.pending.length}
        onRetrySaves={() => void fileState.saveAll()}
      />
      {error || preview.recovery || verified.error || unsavedElsewhere ? (
        <div className="shrink-0 border-b px-3 py-2">
          <WorkspaceRecovery
            preview={preview.recovery}
            folderError={verified.error}
            onRetryFolder={verified.refresh}
            unsavedElsewhere={unsavedElsewhere}
            onDiscardUnsaved={() => void explorer.discardUnavailable()}
            terminalsError={!!error}
            onRetryTerminals={() => void refresh()}
          />
        </div>
      ) : null}
      <EditorDockLayout<EditorBlockId>
        areas={layout.areas}
        blocks={blocks}
        sizes={layout.sizes}
        onSizesChange={setSizes}
        onMoveBlock={moveBlock}
        onCloseBlock={closeBlock}
        onResetSizes={resetLayout}
        center={centerCode}
      />
      <EditorBodyAux
        scope={scope}
        workspaceId={entry.id}
        folder={folder}
        checkout={checkout}
        dock={dock}
        terminalVisible={terminalVisible}
        agentIds={agentTerminalIds(sessions, live)}
        activeAgentId={live?.kind === "agent" ? live.target : undefined}
        killingTitle={killingShell?.title}
        killingId={terminals.killing}
        onClearKilling={() => terminals.setKilling(null)}
        onKillShell={(id) => terminals.killShell(id)}
        projectAccess={projectAccess}
        reviewTabs={reviewTabs}
      />
    </div>
  );
}
