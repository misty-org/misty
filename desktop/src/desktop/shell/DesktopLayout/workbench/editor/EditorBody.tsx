import { useCallback, useEffect, useLayoutEffect, useMemo, useRef } from "react";
import { GitGraph, Plus, SquareTerminal } from "lucide-react";
import {
  EditorDockLayout,
  EmptyState,
  IconButton,
  PaneLoading,
  TabStrip,
  notify,
  type EditorDockBlock,
  type WorkspaceEntry,
} from "@misty/ui";
import { BrowserPane } from "@/features/agents";
import {
  blockSideOf,
  useEditorWorkspaceLayout,
  type EditorBlockId,
} from "@/features/editor";
import { useWorkspaceViewShown } from "@/features/app-windows";
import { openSettings } from "@/features/settings";
import { useShortcutHandler } from "@/features/shortcuts";
import { useProjectListResource, useProjectRepositoryStore, type Space } from "@/features/spaces";
import { ProjectCommitsView } from "@/features/spaces/space_screens";
import { useCheckoutUpdates } from "@/shared/lib/checkout_updates";
import { browserAvailable } from "@/shared/platform/os";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { useNavigationOwner } from "@/desktop/shell/DesktopLayout/shell_modes";
import {
  requestWorkspace,
  worktreesChanged,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/catalog";
import { useExecutionHostId } from "@/desktop/shell/DesktopLayout/workbench/workspaces/execution_host_terminal";
import { KillTerminalDialog } from "@/desktop/shell/DesktopLayout/workbench/workspaces/KillTerminalDialog";
import {
  DockSlot,
  RetainedTerminals,
  createTerminalDock,
  isScopedTerminalId,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/RetainedTerminals";
import { useChatDrafts } from "@/desktop/shell/DesktopLayout/workbench/workspaces/use_chat_drafts";
import { useWorkspaceAgentLauncher } from "@/desktop/shell/DesktopLayout/workbench/workspaces/use_workspace_agent_launcher";
import { useWorkspaceSessions } from "@/desktop/shell/DesktopLayout/workbench/workspaces/use_workspace_sessions";
import { takeWaitingDraft, useWaitingDraft } from "@/desktop/shell/DesktopLayout/workbench/workspaces/work_draft";
import { useWorkspaceCheckoutStatus } from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_checkout_status";
import {
  useVerifiedFolder,
  useWorkspaceFolder,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_folder";
import {
  leaveWorkspaceSession,
  showWorkspaceSession,
  useWorkspaceSession,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_session_view";
import {
  isWorkspaceAgentSession,
  sessionKey,
} from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_sessions";
import { useWorkspaceShells } from "@/desktop/shell/DesktopLayout/workbench/workspaces/workspace_terminals";
import { WorkspaceAgentChat } from "@/desktop/shell/DesktopLayout/workbench/workspaces/WorkspaceAgentChat";
import { WorkspaceChangesPane } from "@/desktop/shell/DesktopLayout/workbench/workspaces/WorkspaceChangesPane";
import { WorkspaceChatTabs } from "@/desktop/shell/DesktopLayout/workbench/workspaces/WorkspaceChatTabs";
import { UnlinkedFolder } from "@/desktop/shell/DesktopLayout/workbench/workspaces/WorkspaceFilesPane";
import { WorkspaceSessionView } from "@/desktop/shell/DesktopLayout/workbench/workspaces/WorkspaceSessionView";
import { workspaceTerminalTool } from "@/desktop/shell/DesktopLayout/workbench/workspaces/WorkspaceTerminalTool";
import { useFileCommands } from "@/desktop/shell/DesktopLayout/workbench/workspaces/files/use_file_commands";
import { useWorkspaceFileState } from "@/desktop/shell/DesktopLayout/workbench/workspaces/files/use_workspace_file_state";
import { useWorkspaceFileTarget } from "@/desktop/shell/DesktopLayout/workbench/workspaces/files/workspace_file_target";
import { beginWorkspaceReview } from "@/desktop/shell/DesktopLayout/workbench/workspaces/files/workspace_review";
import { WorkspaceCodeBlock } from "@/desktop/shell/DesktopLayout/workbench/workspaces/files/WorkspaceCodeBlock";
import { WorkspaceFileTreeBlock } from "@/desktop/shell/DesktopLayout/workbench/workspaces/files/WorkspaceFileTreeBlock";
import { EDITOR_BLOCK_META, EditorToolbarMenu } from "./EditorToolbarMenu";
import { useEditorTerminals } from "./use_editor_terminals";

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
  const spaceId = space?.id ?? "";
  const project = (useProjectListResource(spaceId).data ?? []).find(
    (item) =>
      !!space && item.space_id === space.id && item.id === entry.projectId && !item.archived_at,
  );
  const projectCheckout = useProjectRepositoryStore((state) =>
    project && Object.hasOwn(state.byProjectId, project.id)
      ? state.byProjectId[project.id]
      : undefined,
  );
  const { account } = useNavigationOwner();
  const bound = useWorkspaceFolder(scope, entry.id);
  const checkout = bound ?? projectCheckout;
  const verified = useVerifiedFolder(account, checkout);
  const refreshFolder = verified.refresh;
  const refreshCheckout = useCallback(() => {
    refreshFolder();
    worktreesChanged.run(scope);
  }, [refreshFolder, scope]);
  useCheckoutUpdates(checkout ?? "", refreshCheckout);
  useWorkspaceCheckoutStatus(scope, entry.id, checkout, verified.folder, !!verified.error);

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
  const key = sessionKey(scope, entry.id);
  const { sessions, refresh } = useWorkspaceSessions(scope, key);
  const session = useWorkspaceSession(scope, entry.id);
  const shells = useWorkspaceShells(scope, entry.id);
  const folder = verified.folder?.path ?? checkout;
  const executionHost = useExecutionHostId(scope, folder);
  const dock = useMemo(createTerminalDock, []);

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
    () => undefined,
  );

  useShortcutHandler("workspace.show_explorer", () => toggleBlock("files"), shown);
  useShortcutHandler("workspace.show_changes", () => toggleBlock("changes"), shown);
  useShortcutHandler("chat.toggle_files", () => toggleBlock("files"), shown);
  useShortcutHandler("chat.toggle_changes", () => toggleBlock("changes"), shown);
  useShortcutHandler("chat.toggle_terminal", () => toggleBlock("terminal"), shown);
  useShortcutHandler(
    "chat.toggle_browser",
    () => {
      if (browserAvailable()) toggleBlock("browser");
    },
    shown,
  );

  const launcher = useWorkspaceAgentLauncher(
    account,
    scope,
    entry.id,
    verified.folder?.path,
    entry.name,
  );
  const chats = useChatDrafts(key, launcher.options[0]?.value, session?.target);
  const waitingDraft = useWaitingDraft(scope, entry.id);
  const composing = Boolean(chats.current);
  const { setPrompt } = chats;
  useLayoutEffect(() => {
    if (waitingDraft === undefined || !composing) return;
    const text = takeWaitingDraft(scope, entry.id);
    if (text) setPrompt((before) => (before.trim() ? `${before}\n\n${text}` : text));
  }, [waitingDraft, composing, setPrompt, scope, entry.id]);

  const live = session && hasTauriInternals() ? session : undefined;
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

  const terminalTool = useMemo(
    () =>
      hasTauriInternals()
        ? workspaceTerminalTool({
            scope,
            workspaceId: entry.id,
            folder,
            dock,
            shells,
            agent: live,
            selectedAgent: terminals.selectedAgentTerminal,
            selectAgent: terminals.selectAgentTerminal,
            waiting: verified.busy || terminals.busy,
            onStart: terminals.startShell,
            onGone: terminals.closeShell,
            onClose: terminals.setKilling,
            onAgain: () => void terminals.launch(verified.folder ? "project" : "scratch"),
          })
        : undefined,
    [scope, entry.id, folder, dock, shells, live, terminals, verified.busy, verified.folder],
  );

  const terminalHeader = terminalTool?.tabs ? (
    <TabStrip
      inline
      label="Terminal sessions"
      active={terminalTool.tabs.active ?? ""}
      tabs={terminalTool.tabs.items.map((item) => ({
        id: item.id,
        label: item.label,
        icon: <SquareTerminal aria-hidden="true" />,
        closeLabel: `Close ${item.label}`,
      }))}
      onSelect={(id) => terminalTool.tabs?.select(id)}
      onClose={(id) => terminalTool.tabs?.close(id)}
      after={
        <IconButton label="New terminal" onClick={() => terminalTool.again?.()}>
          <Plus />
        </IconButton>
      }
    />
  ) : undefined;

  const chatTabs = (
    <WorkspaceChatTabs
      scope={scope}
      workspaceId={entry.id}
      name={entry.name}
      sessions={sessions}
      active={live}
      chats={chats}
      focusComposer={() => requestAnimationFrame(() => textareaRef.current?.focus())}
      launcher={launcher}
      busy={terminals.busy || launcher.launching}
      onManageEngines={() => openSettings("engines-clis")}
      onSelect={(item) => {
        if (!isWorkspaceAgentSession(item)) return void terminals.launch(item);
        showWorkspaceSession(scope, entry.id, {
          kind: "agent",
          title: item.label || item.agent || "Agent",
          provider: item.agent || undefined,
          target: item.id,
          mode: "chat",
        });
      }}
    />
  );

  const agentContent = live ? (
    <WorkspaceSessionView
      tabs={chatTabs}
      scope={scope}
      account={account}
      spaceId={space?.id}
      personalSpace={space?.is_personal}
      workspaceId={entry.id}
      name={entry.name}
      folder={verified.folder?.path}
      key={JSON.stringify([scope, entry.id, live.target])}
      session={{
        ...live,
        provider:
          live.provider || sessions.find((item) => item.id === live.target)?.agent || undefined,
      }}
    />
  ) : (
    <WorkspaceAgentChat
      tabs={chatTabs}
      textareaRef={textareaRef}
      key={chats.current?.id ?? "choose-engine"}
      prompt={chats.current?.prompt ?? ""}
      setPrompt={chats.setPrompt}
      selectedEngine={chats.current?.engine}
      onChooseEngine={chats.create}
      launcher={launcher}
      account={account}
      scope={scope}
      spaceId={space?.id}
      personalSpace={space?.is_personal}
      entry={entry}
      folder={verified.folder}
      busy={terminals.busy}
      verifiedBusy={verified.busy}
      onEditWorkspace={editWorkspace}
      onManageEngines={() => openSettings("engines-clis")}
      onSessionStarted={() => chats.current && chats.remove(chats.current.id)}
    />
  );

  const blocks: Partial<Record<EditorBlockId, EditorDockBlock<EditorBlockId>>> = {
    files: {
      id: "files",
      name: EDITOR_BLOCK_META.files.name,
      icon: EDITOR_BLOCK_META.files.icon,
      content:
        verified.folder && fileRoot ? (
          explorer.history ? (
            <WorkspaceFileTreeBlock
              state={fileState}
              name={entry.name}
              root={fileRoot}
              commandsRef={commandsRef}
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
      name: EDITOR_BLOCK_META.changes.name,
      icon: EDITOR_BLOCK_META.changes.icon,
      content:
        checkout && verified.folder ? (
          <WorkspaceChangesPane
            checkout={checkout}
            folder={verified.folder}
            project={project}
            spaceId={space?.id}
            account={account}
            stacked
          />
        ) : (
          noFolder("changes")
        ),
    },
    history: {
      id: "history",
      name: EDITOR_BLOCK_META.history.name,
      icon: EDITOR_BLOCK_META.history.icon,
      content:
        checkout && verified.folder?.git ? (
          <ProjectCommitsView
            checkout={checkout}
            spaceId={space?.id}
            repoLabel={verified.folder.git.repo_name}
            branchLabel={verified.folder.git.branch ?? ""}
            webUrl={null}
          />
        ) : (
          <EmptyState icon={GitGraph} title="This folder isn’t a Git checkout" />
        ),
    },
    terminal: {
      id: "terminal",
      name: EDITOR_BLOCK_META.terminal.name,
      icon: EDITOR_BLOCK_META.terminal.icon,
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
            name: EDITOR_BLOCK_META.browser.name,
            icon: EDITOR_BLOCK_META.browser.icon,
            content: <BrowserPane conversationId={live?.target ?? key} />,
          },
        }
      : {}),
    agent: {
      id: "agent",
      name: EDITOR_BLOCK_META.agent.name,
      icon: EDITOR_BLOCK_META.agent.icon,
      content: agentContent,
    },
  };

  const terminalVisible = Boolean(blockSideOf(layout.areas, "terminal"));
  const killingShell = shells.items.find((item) => item.id === terminals.killing);
  const agentIds = [
    ...new Set([
      ...sessions.filter(isWorkspaceAgentSession).map((item) => item.id),
      ...(live?.kind === "agent" && isScopedTerminalId(live.target) ? [live.target] : []),
    ]),
  ];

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

  const centerCode =
    verified.folder && fileRoot ? (
      <WorkspaceCodeBlock
        state={fileState}
        review={beginWorkspaceReview}
        onRead={(path) => explorer.history?.remember(path)}
        split={layout.splitCode}
        onToggleSplit={toggleSplitCode}
        extraBarControls={toolbarMenu}
      />
    ) : (
      <div className="flex h-full min-h-0 flex-1 flex-col">
        <div className="flex justify-end p-1.5">{toolbarMenu}</div>
        <div className="flex min-h-0 flex-1 items-center justify-center">{noFolder("files")}</div>
      </div>
    );

  return (
    <div className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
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
      {!terminalVisible && (
        <div hidden>
          <DockSlot dock={dock} />
        </div>
      )}
      {hasTauriInternals() && agentIds.length > 0 && (
        <RetainedTerminals
          dock={dock}
          scope={scope}
          workspaceId={entry.id}
          folder={folder ?? ""}
          ids={agentIds}
          active={live?.kind === "agent" ? live.target : undefined}
        />
      )}
      <KillTerminalDialog
        title={killingShell?.title}
        open={!!killingShell}
        onClose={() => terminals.setKilling(null)}
        onKill={async () => {
          if (terminals.killing) await terminals.killShell(terminals.killing);
        }}
      />
    </div>
  );
}
