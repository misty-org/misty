import { useCheckoutUpdates } from "@/shared/lib/checkout_updates";
import { useWorkspaceCheckoutStatus } from "./workspace_checkout_status";
import { useWorkspaceDrafts } from "./files/workspace_drafts";
import { useWorkspaceViewShown } from "@/features/app-windows";
import { useWorkspacePreview } from "./WorkspacePreview";
import { openSimulatorTab } from "./simulator_tab";
import { WorkspaceAgentLaunch } from "./WorkspaceAgentLaunch";
import { beginWorkspaceReview } from "./files/workspace_review";
import { readWorkspaceVersion } from "./files/workspace_files";
import { WorkspaceFiles } from "./files/WorkspaceFiles";
import { useFileCommands } from "./files/use_file_commands";
import { useWorkspaceFileTarget } from "./files/workspace_file_target";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import {
  ArchiveRestore,
  ArrowLeft,
  FileDiff,
  FolderSearch,
  GitBranchPlus,
  Bot,
  FolderOpen,
  FolderGit2,
  PanelsTopLeft,
  Pencil,
  Smartphone,
  SquareTerminal,
} from "lucide-react";
import { useNavigate } from "react-router-dom";
import {
  Button,
  EmptyState,
  NavRow,
  NavRowLabel,
  PaneLoading,
  Text,
  WorkbenchLanding,
  WorkspaceSessionList,
  notify,
  workspaceStatus,
  type ResourceSession,
  type WorkspaceEntry,
} from "@misty/ui";
import {
  controlResourceSession,
  openLinkedTerminal,
  openScratchTerminal,
  openTerminalFolder,
} from "@/features/agents";
import {
  ProjectDiffsView,
  spaceAgentsPath,
  useProjectListResource,
  useProjectRepositoryStore,
  type Space,
} from "@/features/spaces";
import { useShortcutLabel } from "@/features/shortcuts";
import { showFloatingTerminal } from "@/desktop/shell/DesktopLayout/floating_terminal_open";
import { destination } from "@/desktop/shell/DesktopLayout/workbench/ProjectRow";
import { useNavigationOwner } from "@/desktop/shell/DesktopLayout/shell_modes";
import { useWorkspaceFolder, useVerifiedFolder, readWorkspaceFolder } from "./workspace_folder";
import { WorkspaceCheckout } from "./WorkspaceCheckout";
import {
  worktreesChanged,
  requestWorkspace,
  updateLocalWorkspace,
  useWorkspaceCatalog,
} from "./catalog";
import { useWorkspaceSessions, copySessionId } from "./use_workspace_sessions";
import { sessionKey, rememberSession } from "./workspace_sessions";
import { openWorktreeTab, totalWorktreeTabs, useWorktreeTabLayout } from "./workspace_tab_groups";
import { WorkspaceTabGroupHost } from "./WorkspaceTabGroupHost";

export function WorkspaceHome({
  scope,
  id,
  space,
  tabId,
}: {
  scope: string;
  id: string;
  space?: Space;
  tabId?: string;
}) {
  const { items } = useWorkspaceCatalog(scope);
  const entry = items.find((item) => item.id === id);
  if (!entry || entry.archived)
    return (
      <EmptyState
        icon={entry ? ArchiveRestore : PanelsTopLeft}
        title={entry ? "This workspace is archived" : "Workspace unavailable on this computer"}
        action={
          entry
            ? {
                label: "Restore workspace",
                onClick: () => updateLocalWorkspace(scope, id, { archived: false }),
              }
            : {
                label: "Switch workspace",
                onClick: () => requestWorkspace.run(scope, { kind: "switch" }),
              }
        }
      />
    );
  return (
    <WorkspaceBody
      key={sessionKey(scope, id)}
      entry={entry}
      entries={items}
      scope={scope}
      space={space}
      tabId={tabId}
    />
  );
}

function WorkspaceBody({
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
  const navigate = useNavigate();
  const project = (useProjectListResource(space?.id ?? "").data ?? []).find(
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
  const explorer = useWorkspaceFileTarget(
    scope,
    entry.id,
    account,
    verified.folder?.path,
    tabId,
    (action) => {
      if (action === "terminal") return void launch("project");
      if (explorer.pending) {
        notify({ message: "Save or discard your edits before leaving these files." });
        return;
      }
      if (action === "review" && !verified.folder?.git) {
        notify({ message: "Link a Git checkout to review changes." });
        return;
      }
      explorer.close();
      if (action === "review") void launch("review");
      else {
        setReview(undefined);
        setLaunchFolder(verified.folder?.path);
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
  const [launchFolder, setLaunchFolder] = useState<string>();
  useLayoutEffect(() => {
    if (!shown || launchFolder !== verified.folder?.path) setLaunchFolder(undefined);
  }, [shown, launchFolder, verified.folder?.path]);
  const [review, setReview] = useState<string>();
  const preview = useWorkspacePreview(
    scope,
    entry.id,
    explorer.viewId,
    shown && !review && !explorer.request && !launchFolder ? verified.folder?.path : undefined,
    () => requestWorkspace.run(scope, { kind: "inspector" }),
    { account, entries },
  );
  const jump = useShortcutLabel("workspace.jump_local");
  const create = useShortcutLabel("workspace.new_local");
  const quickOpen = useShortcutLabel("workspace.quick_open");
  const [busy, setBusy] = useState(false);
  const simulator = () => openSimulatorTab(space?.id ?? null, entry.id, navigate);
  const commandsRef = useFileCommands(
    explorer,
    !!verified.folder?.git,
    !shown || busy || verified.busy || !!review || !!preview.surface || !!launchFolder,
    simulator,
  );
  const mounted = useRef(false);
  const key = sessionKey(scope, entry.id);
  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  const { sessions, error, refresh, stop } = useWorkspaceSessions(scope, key);
  const tabLayout = useWorktreeTabLayout(scope, entry.id);
  async function launch(action: "scratch" | "folder" | "project" | "review" | ResourceSession) {
    if (busy) return;
    setBusy(true);
    const current = () => mounted.current;
    try {
      let id: string | undefined;
      if (action === "scratch") id = await openScratchTerminal(scope, current);
      else if (action === "folder") id = await openTerminalFolder(scope, current);
      else if (action === "project" || action === "review") {
        if (!checkout || (bound && !verified.folder)) return;
        const live = await readWorkspaceFolder(account, checkout);
        if (!current()) return;
        if (action === "review") {
          if (!live.git) throw new Error("The checkout is no longer available.");
          setReview(checkout);
          return;
        }
        id = await openLinkedTerminal(scope, checkout, current);
      } else {
        await controlResourceSession(scope, action, "reveal", current);
        id = action.id;
      }
      if (!id || !current()) return;
      rememberSession(key, id);
      showFloatingTerminal.run(scope);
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
  const terminal = { label: "New terminal", icon: SquareTerminal, disabled: busy, onClick: () => void launch("scratch") };
  const folder = { label: "Open folder", icon: FolderOpen, disabled: busy, onClick: () => void launch("folder") };
  const agent = {
    label: "Choose an agent",
    icon: Bot,
    onClick: () => navigate(!space || space.is_personal ? "/home/agents" : spaceAgentsPath(space.id)),
  };
  const edit = {
    label: "Edit workspace",
    icon: Pencil,
    onClick: () => requestWorkspace.run(scope, { kind: "edit", id: entry.id } as const),
  };
  const projectActions =
    project && space
      ? [{ label: "Open project", icon: FolderGit2, onClick: () => navigate(destination(space.id, project.id)) }]
      : [];
  if (explorer.request && explorer.viewId && !explorer.history)
    return <PaneLoading label="Restore workspace tabs" />;
  if (explorer.request && explorer.viewId && explorer.history)
    return (
      <WorkspaceFiles
        commandsRef={commandsRef}
        git={!!verified.folder?.git && verified.folder.path === explorer.request.root}
        scope={scope}
        workspaceId={entry.id}
        viewId={explorer.viewId}
        key={JSON.stringify([account, explorer.viewId, explorer.request.root])}
        root={explorer.request.root}
        account={account}
        name={entry.name}
        review={
          space?.id && (!space.is_personal || space.owner_user_id === account)
            ? beginWorkspaceReview
            : undefined
        }
        memory={explorer.history.memory}
        history={explorer.history}
        target={explorer.request.target}
        onRead={explorer.history.remember}
        onClose={() => {
          explorer.close();
          verified.refresh();
        }}
      />
    );
  if (review && review === checkout && verified.folder?.git) {
    return (
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        <div className="flex min-w-0 items-center gap-2 p-1">
          <Button
            variant="quiet"
            icon={ArrowLeft}
            onClick={() => {
              setReview(undefined);
              verified.refresh();
            }}
          >
            Back to workspace
          </Button>
          <Text size="meta" tone="muted">
            {entry.name}
          </Text>
        </div>
        <ProjectDiffsView
          workspaceReview
          trackerProject={project}
          spaceId={space?.id}
          workspaceAccount={account}
          readConflictFile={readWorkspaceVersion}
          hasPendingEdits={() =>
            [...useWorkspaceDrafts.getState().drafts.values()].some(
              (draft) => draft.owner.root === checkout,
            )
          }
          key={review}
          checkout={review}
          repoLabel={verified.folder.git.repo_name}
          defaultBranch={project?.repository_default_branch ?? ""}
          webUrl={null}
        />
      </div>
    );
  }
  if (preview.surface) return preview.surface;
  if (totalWorktreeTabs(tabLayout) > 0)
    return (
      <WorkspaceTabGroupHost
        scope={scope}
        workspaceId={entry.id}
        workspaceName={entry.name}
        layout={tabLayout}
        folder={verified.folder?.path ?? checkout}
        sessions={sessions}
        onOpenExplorer={verified.folder ? () => explorer.browse() : undefined}
        onOpenReview={verified.folder?.git ? () => void launch("review") : undefined}
        onStartTerminal={() => launch(checkout ? "project" : "scratch")}
        onOpenSimulator={simulator}
      />
    );
  const projectTerminal = { label: bound ? "Open workspace terminal" : "Open project terminal", icon: SquareTerminal, disabled: busy || verified.busy, onClick: () => void launch("project") };
  const changes = { label: "Review changes", icon: FileDiff, disabled: busy || verified.busy, onClick: () => void launch("review") };
  return (
    <>
      {shown && launchFolder && launchFolder === verified.folder?.path && (
        <WorkspaceAgentLaunch
          key={launchFolder}
          account={account}
          scope={scope}
          workspaceId={entry.id}
          folder={launchFolder}
          onCancel={() => setLaunchFolder(undefined)}
          onManage={agent.onClick}
          onStarted={() => {
            setLaunchFolder(undefined);
            showFloatingTerminal.run(scope);
            updateLocalWorkspace(scope, entry.id, { lastActivityAt: Date.now() });
            void refresh();
          }}
        />
      )}
      <WorkbenchLanding
        desktopActions
        workspaceName={entry.name}
        description={[workspaceStatus(entry.status).label, project?.name]
          .filter(Boolean)
          .join(", ")}
        actions={
          verified.folder
            ? [
                {
                  label: "Start agent here",
                  icon: Bot,
                  disabled: busy || verified.busy,
                  onClick: () => setLaunchFolder(verified.folder?.path),
                },
                projectTerminal,
              ]
            : [terminal, folder]
        }
        localActions={[
          ...(verified.folder
            ? [
                { label: "Browse files", icon: FolderSearch, onClick: () => explorer.browse() },
                ...(verified.folder.git ? [changes] : []),
              ]
            : !bound && projectCheckout
              ? [projectTerminal]
              : [agent, edit]),
          { label: "Simulator", icon: Smartphone, onClick: simulator },
        ]}
        moreActions={[
          ...(verified.folder ? [terminal, folder] : []),
          ...(verified.folder?.git
            ? [
                {
                  label: "New worktree",
                  icon: GitBranchPlus,
                  onClick: () =>
                    requestWorkspace.run(scope, {
                      kind: "new",
                      projectId: project?.id,
                      folder: checkout,
                      isolated: true,
                    }),
                },
              ]
            : []),
          ...projectActions,
          ...(verified.folder || (!bound && projectCheckout) ? [agent, edit] : []),
          {
            label: "Open workspace tab",
            icon: PanelsTopLeft,
            onClick: () => openWorktreeTab(scope, entry.id, { kind: "terminal", title: "Terminal" }),
          },
          {
            label: "Switch workspace",
            icon: PanelsTopLeft,
            onClick: () => requestWorkspace.run(scope, { kind: "switch" }),
          },
        ]}
        sessions={
          sessions.length || error || checkout || unavailable ? (
            <div className="w-full max-w-sm" aria-label="Workspace terminals">
              {verified.folder && (
                <WorkspaceCheckout
                  folder={verified.folder}
                  busy={busy || verified.busy}
                  onReview={changes.onClick}
                  onRefresh={refreshCheckout}
                />
              )}
              {preview.recovery}
              {verified.error && (
                <NavRow onClick={verified.refresh}>
                  <NavRowLabel>Folder unavailable. Retry</NavRowLabel>
                </NavRow>
              )}
              {unavailable && (
                <>
                  <Text tone="muted" size="meta">
                    Reconnect the original folder to continue editing your unsaved files.
                  </Text>
                  <Button variant="quiet" onClick={() => void explorer.discardUnavailable()}>
                    Discard unsaved file edits
                  </Button>
                </>
              )}
              {!!sessions.length && shown && (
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
              )}
              {error && (
                <NavRow onClick={() => void refresh()}>
                  <NavRowLabel>Retry loading terminals</NavRowLabel>
                </NavRow>
              )}
            </div>
          ) : null
        }
        shortcuts={[
          { label: "Switch workspace", keys: jump },
          { label: "New workspace", keys: create },
          { label: "Quick Open files", keys: verified.folder ? quickOpen : undefined },
        ]}
      />
    </>
  );
}
