import { hasTauriInternals } from "@/shared/platform/tauri";
import { useCheckoutUpdates } from "@/shared/lib/checkout_updates";
import { useWorkspaceCheckoutStatus } from "./workspace_checkout_status";
import { useWorkspaceDrafts } from "./files/workspace_drafts";
import { useWorkspaceViewFocused, useWorkspaceViewShown } from "@/features/app-windows";
import { useWorkspacePreview } from "./WorkspacePreview";
import { beginWorkspaceReview } from "./files/workspace_review";
import { readWorkspaceVersion } from "./files/workspace_files";
import { WorkspaceFiles } from "./files/WorkspaceFiles";
import { useFileCommands } from "./files/use_file_commands";
import { useWorkspaceFileTarget } from "./files/workspace_file_target";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { FileDiff, FolderSearch } from "lucide-react";
import {
  Button,
  ConfirmDeleteDialog,
  EmptyState,
  ErrorState,
  NavRow,
  NavRowLabel,
  PaneLoading,
  Text,
  ToolSuspense,
  WorkspaceSessionList,
  notify,
  type ResourceSession,
  type WorkspaceEntry,
} from "@misty/ui";
import {
  WorkspaceToolsContext,
  controlResourceSession,
  modeTerminalFolder,
  openLinkedTerminal,
  openScratchTerminal,
  readResourceSessions,
  sidePanelWidened,
  terminalAPI,
  useSidePanel,
  type WorkspaceTools,
} from "@/features/agents";
import {
  ProjectDiffsView,
  agentChannelPagePort,
  useProjectListResource,
  useProjectRepositoryStore,
  useSpaceConversationList,
  type Space,
} from "@/features/spaces";
import { openSettings } from "@/features/settings";
import { SimulatorSection } from "@/features/devices/hub";
import { useNavigationOwner } from "@/desktop/shell/DesktopLayout/shell_modes";
import { useWorkspaceFolder, useVerifiedFolder, readWorkspaceFolder } from "./workspace_folder";
import { worktreesChanged, requestWorkspace, updateLocalWorkspace } from "./catalog";
import { useWorkspaceSessions, copySessionId } from "./use_workspace_sessions";
import {
  isWorkspaceAgentSession,
  sessionIds,
  sessionKey,
  rememberSession,
} from "./workspace_sessions";
import {
  closeExecutionHostTerminal,
  isSshBridgeTarget,
  openExecutionHostTerminal,
  parsePairedTarget,
  useExecutionHostId,
} from "./execution_host_terminal";
import { WorkspaceAutomations } from "./WorkspaceAutomations";
import { WorkspaceTerminal } from "./WorkspaceTerminal";
import {
  dropWorkspaceShell,
  readWorkspaceShells,
  selectWorkspaceShell,
  showWorkspaceShell,
  useWorkspaceShells,
} from "./workspace_terminals";
import {
  leaveWorkspaceSession,
  showWorkspaceSession,
  useWorkspaceSession,
} from "./workspace_session_view";
import { useWorkspaceAgentLauncher } from "./use_workspace_agent_launcher";
import { useChatDrafts } from "./use_chat_drafts";
import { WorkspaceChatTabs } from "./WorkspaceChatTabs";
import {
  DockSlot,
  RetainedTerminals,
  createTerminalDock,
  isScopedTerminalId,
} from "./retained_terminals";
import { WorkspaceSessionView } from "./WorkspaceSessionView";
import { WorkspaceAgentChat } from "./WorkspaceAgentChat";

export function WorkspaceBody({
  entry,
  entries,
  scope,
  space,
  tabId,
  automationSpaceId,
  onEditingAutomation,
}: {
  tabId?: string;
  automationSpaceId?: string;
  onEditingAutomation?(editing: boolean): void;
  entry: WorkspaceEntry;
  entries: readonly WorkspaceEntry[];
  scope: string;
  space?: Space;
}) {
  const spaceId = space?.id ?? "";
  const conversations = useSpaceConversationList(entry.projectId ? spaceId : "");
  const AgentChannelPage = agentChannelPagePort.maybe();
  const agentChannel = entry.projectId
    ? (conversations.data ?? []).find(
        (row) =>
          row.kind === "agent" &&
          !row.archived_at &&
          row.readable !== false &&
          Boolean(row.agent_id || row.agent_unavailable) &&
          row.project_id === entry.projectId,
      )
    : undefined;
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
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const explorer = useWorkspaceFileTarget(
    scope,
    entry.id,
    account,
    verified.folder?.path,
    tabId,
    (action) => {
      if (action === "review" && !verified.folder?.git) {
        notify({ message: "Link a Git checkout to review changes." });
        return;
      }
      if (action === "review") void launch("review");
      else {
        leaveWorkspaceSession(scope, entry.id, true);
        requestAnimationFrame(() => textareaRef.current?.focus());
      }
    },
  );
  const unavailable = !verified.busy && explorer.unavailable.length > 0;
  useEffect(() => {
    if (!checkout) return;
    window.addEventListener("focus", refreshFolder);
    return () => window.removeEventListener("focus", refreshFolder);
  }, [checkout, refreshFolder]);
  const shown = useWorkspaceViewShown();
  const launcher = useWorkspaceAgentLauncher(
    account,
    scope,
    entry.id,
    verified.folder?.path,
    entry.name,
  );
  const [review, setReview] = useState<string>();
  const preview = useWorkspacePreview(
    scope,
    entry.id,
    explorer.viewId,
    shown ? verified.folder?.path : undefined,
    () => {},
    { account, entries },
  );
  const [busy, setBusy] = useState(false);
  const simulator = () => useSidePanel.getState().open("simulator");
  const commandsRef = useFileCommands(
    explorer,
    !!verified.folder?.git,
    !shown || busy || verified.busy,
    simulator,
  );
  const [dock] = useState(createTerminalDock);
  const [selectedAgentTerminal, selectAgentTerminal] = useState<string>();
  const mounted = useRef(false);
  const key = sessionKey(scope, entry.id);
  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  const { sessions, error, refresh, stop } = useWorkspaceSessions(scope, key);
  const session = useWorkspaceSession(scope, entry.id);
  const chats = useChatDrafts(key, launcher.options[0]?.value, session?.target);
  const shells = useWorkspaceShells(scope, entry.id);
  const focused = useWorkspaceViewFocused();
  const widened = useSidePanel(sidePanelWidened);
  const filesOpen = useSidePanel((state) => state.panes.includes("files"));
  const changesOpen = useSidePanel((state) => state.panes.includes("changes"));
  const request = explorer.request;
  const terminalOpen = useSidePanel((state) => state.panes.includes("terminal"));
  const [ownShell, setOwnShell] = useState(false);
  useEffect(() => {
    if (request) useSidePanel.getState().open("files");
  }, [request]);
  const opened = useRef({ files: filesOpen, changes: changesOpen, terminal: terminalOpen });
  useEffect(() => {
    const before = opened.current;
    opened.current = { files: filesOpen, changes: changesOpen, terminal: terminalOpen };
    // Unsaved edits bring Files back by themselves, so closing it can't lose them.
    if (before.files && !filesOpen && !explorer.pending) explorer.close();
    if (before.changes && !changesOpen) setReview(undefined);
    if (before.terminal && !terminalOpen) setOwnShell(false);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- only when a tool is closed
  }, [filesOpen, changesOpen, terminalOpen]);
  const folder = verified.folder?.path ?? checkout;
  const showShell = (id: string, title: string, fallback = "") => {
    selectAgentTerminal(undefined);
    showWorkspaceShell(scope, entry.id, {
      id,
      title,
      folder: modeTerminalFolder(scope, id) ?? fallback,
    });
    setOwnShell(true);
    useSidePanel.getState().open("terminal");
  };
  const [killing, setKilling] = useState<string | null>(null);
  const killShell = async (id: string) => {
    if (parsePairedTarget(id) || isSshBridgeTarget(id)) closeExecutionHostTerminal(scope, id);
    else await terminalAPI.close(id).catch(() => undefined);
    closeShell(id);
  };
  const closeShell = (id: string) => {
    if (shells.items.length < 2) useSidePanel.getState().close("terminal");
    dropWorkspaceShell(scope, entry.id, id);
    // A terminal on another computer isn't listed here, so closing it ends it.
    if (parsePairedTarget(id) || isSshBridgeTarget(id)) closeExecutionHostTerminal(scope, id);
  };
  const startShell = async () => {
    if ((await readWorkspaceShells(scope, entry.id)).length) return true;
    const ids = new Set(sessionIds(key));
    const running = ids.size ? await readResourceSessions(scope).catch(() => []) : [];
    if (!mounted.current) return false;
    const last = running.find((item) => ids.has(item.id) && !isWorkspaceAgentSession(item));
    return !!(await launch(last ?? (verified.folder ? "project" : "scratch")));
  };
  const executionHost = useExecutionHostId(scope, folder);
  async function launch(action: "scratch" | "project" | "review" | ResourceSession) {
    if (busy) return;
    setBusy(true);
    const current = () => mounted.current;
    try {
      let id: string | undefined;
      if (action === "scratch") id = await openScratchTerminal(scope, current);
      else if (action === "project" || action === "review") {
        if (!checkout || (bound && !verified.folder)) return;
        const live = await readWorkspaceFolder(account, checkout);
        if (!current()) return;
        if (action === "review") {
          if (!live.git) throw new Error("The checkout is no longer available.");
          setReview(checkout);
          useSidePanel.getState().open("changes");
          return;
        }
        if (executionHost !== "local") {
          const opened = await openExecutionHostTerminal(scope, executionHost, live.path);
          if (!opened.id || !current()) return;
          showShell(opened.id, opened.title || "Terminal", live.path);
          return opened.id;
        }
        id = await openLinkedTerminal(scope, checkout, current);
      } else {
        if (isWorkspaceAgentSession(action)) {
          showWorkspaceSession(scope, entry.id, {
            kind: "agent",
            title: action.label || action.agent || "Agent",
            target: action.id,
            mode: "chat",
          });
          return;
        }
        await controlResourceSession(scope, action, "reveal", current);
        id = action.id;
      }
      if (!id || !current()) return;
      rememberSession(key, id);
      const resumed = typeof action === "object" ? action : undefined;
      showShell(id, resumed?.label || "Terminal", resumed?.folder);
      updateLocalWorkspace(scope, entry.id, { lastActivityAt: Date.now() });
      return id;
    } catch (error) {
      if (current())
        notify({
          tone: "error",
          message:
            error instanceof Error
              ? error.message
              : typeof error === "string"
                ? error
                : "Couldn’t open this terminal.",
        });
    } finally {
      if (current()) {
        setBusy(false);
        void refresh();
      }
    }
  }
  const live = session && hasTauriInternals() ? session : undefined;
  // An agent's chat has its own Files, Changes and Terminal, in the folder that agent works in.
  // The workspace's take their place only when the person asks for the workspace's.
  const inChannel = !live && !!(spaceId && entry.projectId && AgentChannelPage && agentChannel);
  const noFolder = (what: string) =>
    verified.busy ? (
      <PaneLoading label="Checking the folder" />
    ) : (
      <EmptyState
        icon={FolderSearch}
        title={`Link a folder to see its ${what}`}
        action={{
          label: "Edit workspace",
          onClick: () => requestWorkspace.run(scope, { kind: "edit", id: entry.id } as const),
        }}
      />
    );
  const files = (paneTabId?: string) => {
    if (!verified.folder) return noFolder("files");
    if (!request) return <OpenFiles onOpen={() => explorer.browse()} />;
    if (!explorer.viewId || !explorer.history)
      return <PaneLoading label="Restore workspace tabs" />;
    const isExtra = Boolean(paneTabId && paneTabId !== "files");
    const viewId = isExtra ? `${explorer.viewId}::${paneTabId}` : explorer.viewId;
    return (
      <WorkspaceFiles
        key={JSON.stringify([account, viewId, request.root])}
        commandsRef={isExtra ? undefined : commandsRef}
        git={!!verified.folder.git && verified.folder.path === request.root}
        scope={scope}
        workspaceId={entry.id}
        viewId={viewId}
        root={request.root}
        account={account}
        name={entry.name}
        stacked={!widened}
        review={
          space?.id && (!space.is_personal || space.owner_user_id === account)
            ? beginWorkspaceReview
            : undefined
        }
        memory={isExtra ? undefined : explorer.history.memory}
        history={explorer.history}
        target={isExtra ? undefined : request.target}
        onRead={explorer.history.remember}
      />
    );
  };
  const changes = (paneTabId?: string) => {
    if (!checkout || !verified.folder) return noFolder("changes");
    if (!verified.folder.git)
      return <EmptyState icon={FileDiff} title="This folder isn’t a Git checkout" />;
    return (
      <ProjectDiffsView
        key={`${checkout}::${paneTabId ?? "changes"}`}
        workspaceReview
        stacked={!widened}
        trackerProject={project}
        spaceId={space?.id}
        workspaceAccount={account}
        readConflictFile={readWorkspaceVersion}
        hasPendingEdits={() =>
          [...useWorkspaceDrafts.getState().drafts.values()].some(
            (draft) => draft.owner.root === checkout,
          )
        }
        checkout={checkout}
        repoLabel={verified.folder.git.repo_name}
        defaultBranch={project?.repository_default_branch ?? ""}
        webUrl={null}
      />
    );
  };
  // The Toolkit is the only visible host for a retained agent PTY.
  // Structured sessions (sess_*) do not own a PTY, so Terminal falls back to the workspace shell.
  const agentTab = live;
  const agentHasPty =
    agentTab?.kind === "agent" &&
    (Boolean(parsePairedTarget(agentTab.target)) || isScopedTerminalId(agentTab.target));
  const retained =
    agentTab?.kind === "agent" &&
    !parsePairedTarget(agentTab.target) &&
    isScopedTerminalId(agentTab.target);
  const showingAgent = agentHasPty && (selectedAgentTerminal === agentTab.target || !shells.active);
  const tools: WorkspaceTools = {
    ...(!inChannel || request ? { files: { render: files } } : {}),
    ...(!inChannel || (review && review === checkout) ? { changes: { render: changes } } : {}),
    ...(hasTauriInternals() && (!inChannel || (ownShell && shells.items.length))
      ? {
          terminal: {
            render: () =>
              showingAgent && retained ? (
                <DockSlot dock={dock} />
              ) : (
                <WorkspaceTerminal
                  scope={scope}
                  shell={
                    showingAgent
                      ? {
                          id: agentTab.target,
                          title: agentTab.title,
                          folder: folder ?? "",
                        }
                      : shells.active
                  }
                  waiting={verified.busy || busy}
                  onStart={startShell}
                  onGone={showingAgent ? () => leaveWorkspaceSession(scope, entry.id) : closeShell}
                />
              ),
            tabs: {
              items: [
                ...(agentTab ? [{ id: agentTab.target, label: agentTab.title }] : []),
                ...shells.items.map((shell, index) => ({
                  id: shell.id,
                  label:
                    shell.title === "Terminal" && index ? `Terminal ${index + 1}` : shell.title,
                })),
              ],
              active: showingAgent ? agentTab.target : shells.active?.id,
              select: (id) => {
                selectAgentTerminal(id === agentTab?.target ? id : undefined);
                if (id !== agentTab?.target) selectWorkspaceShell(scope, entry.id, id);
              },
              close: (id) => {
                if (id === agentTab?.target) useSidePanel.getState().close("terminal");
                else setKilling(id);
              },
            },
            again: () => void launch(verified.folder ? "project" : "scratch"),
          },
        }
      : {}),
    ...(preview.surface ? { ports: { render: () => preview.surface } } : {}),
    ...(hasTauriInternals()
      ? {
          simulator: {
            render: () => (
              <SimulatorSection simulator={{ workspaceName: entry.name, active: focused }} />
            ),
          },
        }
      : {}),
    automations: {
      keep: true,
      render: () => (
        <WorkspaceAutomations
          workspace={{
            id: entry.id,
            name: entry.name,
            projectId: entry.projectId,
            open: entries.filter((item) => !item.archived).map((item) => item.id),
          }}
          spaceId={automationSpaceId}
          onEditingChange={onEditingAutomation}
        />
      ),
    },
  };
  const tabs = (
    <WorkspaceChatTabs
      scope={scope}
      workspaceId={entry.id}
      name={entry.name}
      sessions={sessions}
      active={live}
      chats={chats}
      focusComposer={() => requestAnimationFrame(() => textareaRef.current?.focus())}
      launcher={launcher}
      busy={busy || launcher.launching}
      onManageEngines={() => openSettings("engines-clis")}
      onSelect={(item) => {
        if (!isWorkspaceAgentSession(item)) return void launch(item);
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
  const showRunningSessions =
    shown &&
    sessions.length > 0 &&
    (!live ||
      sessions.length > 1 ||
      sessions.some((item) => item.binding === "unbound" || item.binding === "pending"));
  const overview = showRunningSessions ? (
    <section aria-label="Running sessions" className="mx-2 flex flex-col py-3">
      <WorkspaceSessionList
        sessions={sessions}
        busy={busy}
        onRefresh={() => void refresh()}
        onResume={(session) => void launch(session)}
        onStop={async (session) => {
          await stop(session);
          if (mounted.current)
            updateLocalWorkspace(scope, entry.id, { lastActivityAt: Date.now() });
        }}
        onCopyId={(session) => void copySessionId(session)}
      />
    </section>
  ) : undefined;
  const page = () => {
    if (live)
      return (
        <WorkspaceSessionView
          tabs={tabs}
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
          overview={overview}
        />
      );
    if (spaceId && entry.projectId && AgentChannelPage) {
      if (conversations.error) {
        return (
          <ErrorState
            title="Couldn’t load the agent channel"
            line={typeof conversations.error === "string" ? conversations.error : undefined}
          />
        );
      }
      if (!conversations.data) return <PaneLoading label="Loading agent chat" />;
      if (agentChannel) {
        return (
          <ToolSuspense label="Loading the agent channel" what="the agent channel">
            <AgentChannelPage key={agentChannel.id} spaceId={spaceId} channel={agentChannel} />
          </ToolSuspense>
        );
      }
    }
    return (
      <WorkspaceAgentChat
        tabs={tabs}
        textareaRef={textareaRef}
        key={chats.current?.id ?? "choose-engine"}
        prompt={chats.current?.prompt ?? ""}
        setPrompt={chats.setPrompt}
        selectedEngine={chats.current?.engine}
        onChooseEngine={chats.create}
        setSelectedEngine={chats.setEngine}
        launcher={launcher}
        account={account}
        scope={scope}
        spaceId={space?.id}
        personalSpace={space?.is_personal}
        entry={entry}
        folder={verified.folder}
        busy={busy}
        verifiedBusy={verified.busy}
        onEditWorkspace={() => requestWorkspace.run(scope, { kind: "edit", id: entry.id } as const)}
        onManageEngines={() => openSettings("engines-clis")}
        onSessionStarted={() => chats.current && chats.remove(chats.current.id)}
        overview={overview}
        recovery={
          error || preview.recovery || verified.error || unavailable ? (
            <div className="flex w-full flex-col gap-2" aria-label="Workspace terminals">
              {preview.recovery}
              {verified.error && (
                <NavRow onClick={verified.refresh}>
                  <NavRowLabel>
                    {/agents host|host is gone|host didn(?:'|’)t answer/i.test(verified.error)
                      ? "Agents host unavailable. Retry"
                      : "Folder unavailable. Retry"}
                  </NavRowLabel>
                </NavRow>
              )}
              {unavailable && (
                <div className="flex items-center justify-between gap-2 rounded-[var(--radius-md)] border-[length:var(--hairline)] border-[var(--workbench-divider)] px-3 py-2">
                  <Text tone="muted" size="meta">
                    Reconnect the original folder to continue editing your unsaved files.
                  </Text>
                  <Button variant="quiet" onClick={() => void explorer.discardUnavailable()}>
                    Discard unsaved file edits
                  </Button>
                </div>
              )}
              {error && (
                <NavRow onClick={() => void refresh()}>
                  <NavRowLabel>Retry loading terminals</NavRowLabel>
                </NavRow>
              )}
            </div>
          ) : null
        }
      />
    );
  };
  const killingShell = shells.items.find((item) => item.id === killing);
  const agentIds = [
    ...new Set([
      ...sessions.filter(isWorkspaceAgentSession).map((item) => item.id),
      ...(live?.kind === "agent" && isScopedTerminalId(live.target) ? [live.target] : []),
    ]),
  ];
  return (
    <WorkspaceToolsContext value={tools}>
      {page()}
      {!terminalOpen && (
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
      <ConfirmDeleteDialog
        open={!!killingShell}
        onOpenChange={(open) => {
          if (!open) setKilling(null);
        }}
        title={`Kill "${killingShell?.title ?? "terminal"}"?`}
        what="Its shell and anything running in it stop now. This can't be undone."
        confirmLabel="Kill"
        onConfirm={async () => {
          if (killing) await killShell(killing);
          setKilling(null);
        }}
      />
    </WorkspaceToolsContext>
  );
}

/** Files opens on the workspace's folder the first time it is picked. */
function OpenFiles({ onOpen }: { onOpen(): void }) {
  const open = useRef(onOpen);
  useEffect(() => open.current(), []);
  return <PaneLoading label="Opening files" />;
}
