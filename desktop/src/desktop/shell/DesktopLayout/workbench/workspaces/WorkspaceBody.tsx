import { hasTauriInternals } from "@/shared/platform/tauri";
import { useCheckoutUpdates } from "@/shared/lib/checkout_updates";
import { usePlacedFolder } from "@/desktop/shell/DesktopLayout/workbench/repository_registry";
import { useWorkspaceCheckoutStatus } from "./workspace_checkout_status";
import { useWorkspaceViewFocused, useWorkspaceViewShown } from "@/features/app-windows";
import { useWorkspacePreview } from "./WorkspacePreview";
import { useFileCommands } from "./files/use_file_commands";
import { useWatchedCheckout } from "./files/watch_checkout";
import { useWorkspaceFileTarget } from "./files/workspace_file_target";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { notify, type ResourceSession, type WorkspaceEntry } from "@misty/ui";
import { ChatQuadrants, EmptyChatQuadrant } from "./ChatQuadrants";
import { chatOf, chatSplitActions } from "./chat_split";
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
} from "@/features/agents";
import { useProjectListResource, useProjectRepositoryStore, type Space } from "@/features/spaces";
import { openSettings } from "@/features/settings";
import { useNavigationOwner } from "@/desktop/shell/DesktopLayout/shell_modes";
import { useWorkspaceFolder, useVerifiedFolder, readWorkspaceFolder } from "./workspace_folder";
import { chatFolder } from "./elsewhere/chat_folder";
import { worktreesChanged, requestWorkspace, updateLocalWorkspace } from "./catalog";
import { useWorkspaceSessions } from "./use_workspace_sessions";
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
import { RunningSessions } from "./RunningSessions";
import { WorkspaceRecovery } from "./WorkspaceRecovery";
import { KillTerminalDialog } from "./KillTerminalDialog";
import { workspaceToolset } from "./WorkspaceToolset";
import { workspaceTerminalTool } from "./WorkspaceTerminalTool";
import {
  dropWorkspaceShell,
  readWorkspaceShells,
  showWorkspaceShell,
  useWorkspaceShells,
} from "./workspace_terminals";
import {
  leaveWorkspaceSession,
  showWorkspaceSession,
  useWorkspaceSession,
  type WorkspaceSession,
} from "./workspace_session_view";
import { MOST_DOCK_PANELS, dockPanel, focusDockPanel, useWorkspaceDock } from "./workspace_dock";
import { useWorkspaceAgentLauncher } from "./use_workspace_agent_launcher";
import { useChatDrafts } from "./use_chat_drafts";
import { takeWaitingDraft, useWaitingDraft } from "./work_draft";
import { WorkspaceChatTabs } from "./WorkspaceChatTabs";
import {
  DockSlot,
  RetainedTerminals,
  TerminalSlot,
  createTerminalDock,
  isScopedTerminalId,
} from "./RetainedTerminals";
import { WorkspaceSessionView } from "./WorkspaceSessionView";
import { WorkspaceAgentChat } from "./WorkspaceAgentChat";

export function WorkspaceBody({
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
  const checkout = usePlacedFolder(scope, bound ?? projectCheckout);
  const verified = useVerifiedFolder(account, checkout);
  const refreshFolder = verified.refresh;
  const refreshCheckout = useCallback(() => {
    refreshFolder();
    worktreesChanged.run(scope);
  }, [refreshFolder, scope]);
  useCheckoutUpdates(checkout ?? "", refreshCheckout);
  useWorkspaceCheckoutStatus(scope, entry.id, checkout, verified.folder, !!verified.error);
  useWatchedCheckout(account, checkout, verified.folder?.path);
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
    checkout,
  );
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
  const layout = useWorkspaceDock(scope, entry.id);
  const canDock = layout.panels.length < MOST_DOCK_PANELS;
  const chats = useChatDrafts(key, launcher.options[0]?.value, session?.target);
  const waitingDraft = useWaitingDraft(scope, entry.id);
  const composing = Boolean(chats.current);
  const { setPrompt } = chats;
  useLayoutEffect(() => {
    if (waitingDraft === undefined || !composing || !shown) return;
    const text = takeWaitingDraft(scope, entry.id);
    if (text) setPrompt((before) => (before.trim() ? `${before}\n\n${text}` : text));
  }, [waitingDraft, composing, shown, setPrompt, scope, entry.id]);
  const shells = useWorkspaceShells(scope, entry.id);
  const focused = useWorkspaceViewFocused();
  const widened = useSidePanel(sidePanelWidened);
  const filesOpen = useSidePanel((state) => state.panes.includes("files"));
  const changesOpen = useSidePanel((state) => state.panes.includes("changes"));
  const request = explorer.request;
  const terminalOpen = useSidePanel((state) => state.panes.includes("terminal"));
  useEffect(() => {
    if (request) useSidePanel.getState().open("files");
  }, [request]);
  const opened = useRef({ files: filesOpen, changes: changesOpen, terminal: terminalOpen });
  useEffect(() => {
    const before = opened.current;
    opened.current = { files: filesOpen, changes: changesOpen, terminal: terminalOpen };
    // Unsaved edits bring Files back by themselves, so closing it can't lose them.
    if (before.files && !filesOpen && !explorer.pending) explorer.close();
    // eslint-disable-next-line react-hooks/exhaustive-deps -- only when a tool is closed
  }, [filesOpen, changesOpen, terminalOpen]);
  const folder = verified.folder?.path ?? checkout;
  const showShell = (id: string, title: string, fallback = "") => {
    selectAgentTerminal(id);
    showWorkspaceShell(scope, entry.id, {
      id,
      title,
      folder: modeTerminalFolder(scope, id) ?? fallback,
    });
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
    return !!(await launch(
      last ?? (verified.folder || executionHost !== "local" ? "project" : "scratch"),
    ));
  };
  const executionHost = useExecutionHostId(scope, folder);
  async function launch(action: "scratch" | "project" | "review" | ResourceSession) {
    if (busy) return;
    setBusy(true);
    const current = () => mounted.current;
    try {
      let id: string | undefined;
      // Every terminal of a project on another computer opens there.
      if (action === "scratch" && executionHost === "local")
        id = await openScratchTerminal(scope, current);
      else if (typeof action === "string") {
        if (!checkout || (bound && !verified.folder && executionHost === "local")) return;
        const live = await readWorkspaceFolder(account, checkout);
        if (!current()) return;
        if (action === "review") {
          if (!live.git) throw new Error("The checkout is no longer available.");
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
          showWorkspaceSession(scope, entry.id, chatOf(action));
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
  const editWorkspace = () => requestWorkspace.run(scope, { kind: "edit", id: entry.id } as const);
  const tools = workspaceToolset({
    entry,
    scope,
    account,
    spaceId: space?.id,
    project,
    explorer,
    commandsRef,
    checkout,
    verified,
    stacked: !widened,
    simulatorActive: focused,
    preview: preview.surface,
    onEditWorkspace: editWorkspace,
    terminal: () =>
      workspaceTerminalTool({
        scope,
        workspaceId: entry.id,
        folder,
        dock,
        shells,
        // The Toolkit's Terminal is the workspace's own shells. An agent's CLI is a tab.
        agent: undefined,
        selectedAgent: selectedAgentTerminal,
        selectAgent: selectAgentTerminal,
        waiting: verified.busy || busy,
        onStart: startShell,
        onGone: closeShell,
        onClose: setKilling,
        onAgain: () => void launch(verified.folder ? "project" : "scratch"),
      }),
  });
  // The one bar carries the workspace's tabs for the quadrant that has the focus, so a tab picked
  // there opens in that quadrant.
  const tabsFor = (shown: WorkspaceSession | undefined) => (
    <WorkspaceChatTabs
      scope={scope}
      workspaceId={entry.id}
      name={entry.name}
      sessions={sessions}
      active={shown}
      chats={chats}
      focusComposer={() => requestAnimationFrame(() => textareaRef.current?.focus())}
      launcher={launcher}
      busy={busy || launcher.launching}
      onManageEngines={() => openSettings("engines-clis")}
      onSelect={(item) => {
        if (!isWorkspaceAgentSession(item)) return void launch(item);
        showWorkspaceSession(scope, entry.id, chatOf(item));
      }}
      onDock={canDock ? (item) => void dockPanel(scope, entry.id, chatOf(item)) : undefined}
      onStartTerminal={
        // An agent on another computer has no terminal here, so its tabs are chats.
        launcher.elsewhere
          ? undefined
          : (engine) =>
              void launcher.start(engine, "", undefined, "terminal").catch((cause: unknown) =>
                notify({
                  tone: "error",
                  message: cause instanceof Error ? cause.message : String(cause),
                }),
              )
      }
    />
  );
  const showRunningSessions =
    shown &&
    sessions.length > 0 &&
    (!live ||
      sessions.length > 1 ||
      sessions.some((item) => item.binding === "unbound" || item.binding === "pending"));
  const overview = showRunningSessions ? (
    <RunningSessions
      sessions={sessions}
      busy={busy}
      onRefresh={() => void refresh()}
      onResume={(session) => void launch(session)}
      onStop={async (session) => {
        await stop(session);
        if (mounted.current) updateLocalWorkspace(scope, entry.id, { lastActivityAt: Date.now() });
      }}
    />
  ) : undefined;
  const sessionPage = (shown: WorkspaceSession, index: number, focused: boolean) => (
    <WorkspaceSessionView
      tabs={tabsFor(shown)}
      scope={scope}
      account={account}
      spaceId={space?.id}
      workspaceId={entry.id}
      name={entry.name}
      folder={chatFolder(verified.folder, checkout)}
      key={JSON.stringify([scope, entry.id, shown.target])}
      session={{
        ...shown,
        provider:
          shown.provider || sessions.find((item) => item.id === shown.target)?.agent || undefined,
      }}
      overview={focused ? overview : undefined}
      terminal={<TerminalSlot dock={dock} id={shown.target} />}
      panelActions={chatSplitActions(scope, entry.id, layout, index, true)}
    />
  );
  /** A quadrant without the focus: the chat it holds, until a press brings the focus to it. */
  const heldPage = (index: number) => {
    const held = hasTauriInternals() ? layout.panels[index]?.session : undefined;
    if (held) return sessionPage(held, index, false);
    return <EmptyChatQuadrant onChoose={() => focusDockPanel(scope, entry.id, index)} />;
  };
  const page = (index: number) => {
    if (live) return sessionPage(live, index, true);
    return (
      <WorkspaceAgentChat
        tabs={tabsFor(undefined)}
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
        entry={entry}
        folder={verified.folder}
        busy={busy}
        verifiedBusy={verified.busy}
        onEditWorkspace={editWorkspace}
        onManageEngines={() => openSettings("engines-clis")}
        onSessionStarted={() => chats.current && chats.remove(chats.current.id)}
        overview={overview}
        panelActions={chatSplitActions(scope, entry.id, layout, index, false)}
        recovery={
          error || preview.recovery || verified.error || unavailable ? (
            <WorkspaceRecovery
              preview={preview.recovery}
              folderError={verified.error}
              onRetryFolder={verified.refresh}
              unsavedElsewhere={unavailable}
              onDiscardUnsaved={() => void explorer.discardUnavailable()}
              terminalsError={!!error}
              onRetryTerminals={() => void refresh()}
            />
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
      {layout.panels.length > 1 ? (
        <ChatQuadrants
          quadrants={layout.panels.map((panel, index) => ({
            id: panel.id,
            focused: index === layout.focused,
            onFocus: () => focusDockPanel(scope, entry.id, index),
            content: index === layout.focused ? page(index) : heldPage(index),
          }))}
        />
      ) : (
        page(0)
      )}
      {/* The agents' terminals rest here, out of sight, until a tab that is one takes it. */}
      <div hidden>
        <DockSlot dock={dock} />
      </div>
      {hasTauriInternals() && agentIds.length > 0 && (
        <RetainedTerminals
          dock={dock}
          scope={scope}
          workspaceId={entry.id}
          folder={folder ?? ""}
          ids={agentIds}
          active={live?.kind === "agent" ? live.target : undefined}
          apart
        />
      )}
      <KillTerminalDialog
        title={killingShell?.title}
        open={!!killingShell}
        onClose={() => setKilling(null)}
        onKill={async () => {
          if (killing) await killShell(killing);
        }}
      />
    </WorkspaceToolsContext>
  );
}
