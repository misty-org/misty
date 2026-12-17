import { useListCommands } from "./use_list_commands";
import { useWorkspaceCards } from "./workspaces/workspace_cards";
import { destination, projectRow, OpenElsewhere } from "./ProjectRow";
import { useProjectControls } from "./ProjectCheckout";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { requestWorkspace, useWorkspaceCatalog, worktreesChanged } from "./workspaces/catalog";
import { workspaceSections } from "./workspaces/WorkspaceSections";
import { type ReactNode, useEffect, useMemo, useRef, useLayoutEffect, useState } from "react";
import {
  FolderGit2,
  FolderOpen,
  GitBranch,
  LayoutDashboard,
  Pencil,
  Plus,
  RefreshCw,
  Settings2,
  SquareTerminal,
} from "lucide-react";
import {
  IconButton,
  MenuItem,
  RenameItemDialog,
  PaneLoading,
  Text,
  WorkbenchSidebar,
  notify,
  type WorkbenchRow,
  type WorkbenchSection,
} from "@misty/ui";
import {
  NewAgentDialogOpen,
  agentThreadPath,
  openLinkedTerminal,
  usePersonalAgentsStore,
  useSpaceAgents,
} from "@/features/agents";
import {
  activeLayoutView,
  allLayoutViews,
  spaceWindow,
  useSpaceWindowStore,
  useWorkspaceStore,
  workspaceSurfaceFromRoute,
  type WorkspaceView,
} from "@/features/app-windows";
import {
  createHubWorkspace,
  selectHubWorkspace,
  spaceCan,
  spaceHubPath,
  spaceTasksPath,
  useHubWorkspaces,
  useProjectListResource,
  useProjectRepositoryStore,
  useSpaceConversationList,
  useWindowSpace,
  type Space,
} from "@/features/spaces";
import { defaults, preferences } from "./preferences";
import { requestAgentSettings } from "@/shared/lib/open_agent_settings";
import { WorkspaceTabIcon } from "@/desktop/shell/DesktopLayout/WorkspaceTabIcon";
import {
  localPagePath,
  navigationKey,
  useNavigationOwner,
} from "@/desktop/shell/DesktopLayout/shell_modes";
import { openNewTab, openSidebarRoute } from "@/desktop/shell/DesktopLayout/space_navigation";
import { revealDestination } from "@/desktop/shell/DesktopLayout/use_shell_navigation";
import { WorkbenchOnboarding } from "./WorkbenchOnboarding";
import { WorkbenchBotProfile } from "./WorkbenchBotProfile";
import { WorkbenchBotTools } from "./WorkbenchBotTools";
import { WorktreeDialog } from "./WorktreeDialog";
import {
  failureText,
  linkedRepositories,
  revealWorktree,
  useWorktrees,
  type LinkedRepository,
} from "./worktrees";

type SessionRow = Pick<WorkbenchRow, "id" | "title"> & {
  agentId?: string | null;
  current: boolean;
  content: ReactNode;
};
type Open = (view: WorkspaceView) => void;
type Rename = { name: string; save(name: string): void };
function WorkbenchList({
  account,
  scope,
  sessions,
  sessionsNotice,
  space,
  onOpen,
}: {
  account: string;
  scope: string;
  sessions: readonly SessionRow[];
  sessionsNotice?: ReactNode;
  space?: Space;
  onOpen: Open;
}) {
  const spaceId = space?.id ?? "";
  const layout = useWorkspaceStore((s) => s.layout);
  const current = activeLayoutView(layout);
  const state = preferences.useEntry(scope) ?? defaults;
  const [addingBot, setAddingBot] = useState(false);
  const [rename, setRename] = useState<Rename>();
  const [creating, setCreating] = useState<LinkedRepository>();
  const hub = useHubWorkspaces(spaceId);
  const desktop = hasTauriInternals();
  const focusWorkspacesRef = useListCommands(scope, desktop, !!space);
  const catalog = useWorkspaceCatalog(desktop ? scope : undefined);
  const result = useProjectListResource(spaceId);
  const paths = useProjectRepositoryStore((s) => s.byProjectId);
  const projects = useMemo(
    () => (result.data ?? []).filter((p) => p.space_id === spaceId && !p.archived_at),
    [result.data, spaceId],
  );
  const repos = useMemo(
    () => linkedRepositories(spaceId, projects, paths),
    [spaceId, projects, paths],
  );
  const trees = useWorktrees(account, repos);
  const cards = useWorkspaceCards(desktop ? scope : "", catalog, trees.rows);
  const refreshTrees = trees.refresh;
  useEffect(
    () =>
      worktreesChanged.listen((owner) => {
        if (owner === scope) refreshTrees();
      }),
    [scope, refreshTrees],
  );
  const agents = useSpaceAgents(spaceId);
  const owner = usePersonalAgentsStore((s) => s.accountId);
  const conversations = useSpaceConversationList(spaceId).data;
  const mounted = useRef(false);
  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  async function visitFolder(path: string, show = false) {
    if (!mounted.current || spaceWindow().spaceId !== space?.id) return;
    try {
      if (show) await revealWorktree(account, path);
      else {
        await openLinkedTerminal(scope, path);
        if (mounted.current && spaceWindow().spaceId === spaceId)
          revealDestination(localPagePath(spaceId, "terminal"), onOpen);
      }
    } catch (error) {
      if (mounted.current) notify({ tone: "error", message: failureText(error) });
    }
  }

  const controls = useProjectControls(scope, space, result.error ? [] : projects, desktop);
  const sections: WorkbenchSection[] = [];
  const tabs = allLayoutViews(layout).filter((v) => !v.placeholder);
  sections.push({
    id: "tabs",
    title: "Open tabs",
    tools: (
      <IconButton label="New tab" onClick={() => openNewTab(onOpen)}>
        <Plus />
      </IconButton>
    ),
    empty: tabs.length ? undefined : "No tabs open",
    rows: tabs.map((view) => ({
      id: "tab:" + view.id,
      title: view.title || "New tab",
      icon: <WorkspaceTabIcon view={view} />,
      current: current?.id === view.id,
      updatedAt: view.lastFocusedAt,
      onOpen: () => onOpen(view),
      actions: () => (
        <>
          <MenuItem
            icon={Pencil}
            label="Rename tab"
            onSelect={() =>
              setRename({
                name: view.title,
                save: (name) => useWorkspaceStore.getState().renameView(view.id, name),
              })
            }
          />
          {workspaceSurfaceFromRoute(view.route) && (
            <OpenElsewhere route={view.route} onOpen={onOpen} />
          )}
        </>
      ),
    })),
  });

  if (desktop)
    sections.push(
      ...workspaceSections(
        scope,
        spaceId || null,
        catalog,
        projects,
        current ?? undefined,
        onOpen,
        cards,
      ),
    );

  if (space) {
    const hubPath = spaceHubPath(spaceId);
    sections.push({
      id: "workspaces",
      title: desktop ? "Hub layouts" : "Workspaces",
      tools: (
        <IconButton
          label={desktop ? "New Hub layout" : "New workspace"}
          onClick={() => {
            createHubWorkspace(spaceId);
            openSidebarRoute(hubPath, onOpen);
          }}
        >
          <Plus />
        </IconButton>
      ),
      rows: hub.workspaces.map((ws) => ({
        id: "workspace:" + ws.id,
        title: ws.name,
        detail: ws.panes.length === 1 ? "1 pane" : ws.panes.length + " panes",
        keywords: ws.panes.map((p) => p.kind).join(" "),
        icon: <LayoutDashboard />,
        current: ws.id === hub.activeId && current?.route === hubPath,
        onOpen: (event) => {
          selectHubWorkspace(spaceId, ws.id);
          openSidebarRoute(hubPath, onOpen, event);
        },
      })),
    });
    const linkedById = new Map(repos.map((repo) => [repo.id, repo]));
    sections.push({
      id: "projects",
      title: "Projects",
      tools: (
        <>
          <IconButton label="Refresh projects" onClick={() => void result.reload({ force: true })}>
            <RefreshCw />
          </IconButton>
          {spaceCan(space, "projects.create") && (
            <IconButton
              label="New project"
              onClick={() =>
                openSidebarRoute(
                  spaceTasksPath(spaceId, new URLSearchParams({ newProject: "1" })),
                  onOpen,
                )
              }
            >
              <Plus />
            </IconButton>
          )}
        </>
      ),
      empty:
        projects.length || result.error ? undefined : result.data ? (
          "No projects"
        ) : (
          <PaneLoading inline label="Loading projects" />
        ),
      notice: result.error ? (
        <Text size="meta" tone="muted" className="px-2" wrap>
          Couldn’t refresh projects.
        </Text>
      ) : undefined,
      rows: projects.map((project) => {
        const repo = linkedById.get(project.id);
        return projectRow(project, repo, onOpen, setCreating, controls.row(project, repo));
      }),
    });

    if (repos.length) {
      const rows: WorkbenchRow[] = trees.rows.flatMap((repo) =>
        repo.worktrees.map((tree) => {
          const title =
            tree.branch?.replace(/^refs\/heads\//, "") ||
            (tree.detached ? "Detached HEAD" : tree.bare ? "Bare repository" : "Worktree");
          const terminal = !tree.prunable && !tree.bare;
          const status = tree.main ? "main" : tree.prunable ? "prunable" : tree.bare ? "bare" : "";
          return {
            id: JSON.stringify(["tree", repo.id, tree.path]),
            title,
            icon: <GitBranch />,
            detail: status ? repo.name + " (" + status + ")" : repo.name,
            keywords: tree.path,
            onOpen: () => void visitFolder(tree.path, !terminal),
            actions: () => (
              <>
                {terminal && (
                  <MenuItem
                    icon={SquareTerminal}
                    label="Open in Terminal"
                    onSelect={() => void visitFolder(tree.path)}
                  />
                )}
                {terminal && desktop && (
                  <MenuItem
                    icon={LayoutDashboard}
                    label="New workspace here"
                    onSelect={() =>
                      requestWorkspace.run(scope, {
                        kind: "new",
                        projectId: repo.id,
                        folder: tree.path,
                      })
                    }
                  />
                )}
                <MenuItem
                  icon={FolderOpen}
                  label="Show in folder"
                  onSelect={() => void visitFolder(tree.path, true)}
                />
                <MenuItem
                  icon={FolderGit2}
                  label="Open project"
                  onSelect={() => openSidebarRoute(destination(spaceId, repo.id), onOpen)}
                />
                <MenuItem
                  icon={GitBranch}
                  label="New worktree"
                  onSelect={() => setCreating(repo)}
                />
              </>
            ),
          };
        }),
      );
      const errors = trees.rows.filter((r) => r.error);
      sections.push({
        id: "worktrees",
        title: "Worktrees",
        rows,
        tools: (
          <IconButton label="Refresh worktrees" disabled={trees.busy} onClick={trees.refresh}>
            <RefreshCw />
          </IconButton>
        ),
        empty:
          rows.length || errors.length ? undefined : trees.busy ? (
            <PaneLoading inline label="Loading worktrees" />
          ) : (
            "No worktrees"
          ),
        notice: errors.length
          ? errors.map((r) => (
              <Text key={r.id} size="meta" tone="muted" className="px-2" wrap>
                {r.name} — {r.error}
              </Text>
            ))
          : undefined,
      });
    }
  }

  const available = owner === account ? agents : [];
  const byAgent = new Map(available.map((a) => [a.id, a]));
  const represented = new Set(sessions.map((s) => s.agentId));
  sections.unshift({
    id: "agents",
    title: "Bots",
    tools: <WorkbenchBotTools spaceId={spaceId} onOpen={onOpen} onAdd={() => setAddingBot(true)} />,
    notice:
      sessionsNotice ??
      (available.length || sessions.length ? undefined : (
        <WorkbenchOnboarding slot="bots" onOpen={onOpen} />
      )),
    rows: [
      ...sessions.map((session): WorkbenchRow => {
        const agent = session.agentId ? byAgent.get(session.agentId) : undefined;
        return {
          id: "session:" + session.id,
          title: session.title,
          icon: null,
          current: session.current,
          content: session.content,
          keywords: [agent?.name, agent?.engine, agent?.description].join(" "),
          onOpen: (event) => openSidebarRoute(agentThreadPath(spaceId, session.id), onOpen, event),
        };
      }),
      ...available
        .filter((a) => !represented.has(a.id))
        .map((agent): WorkbenchRow => {
          const channel = conversations?.find(
            (c) =>
              c.space_id === spaceId &&
              c.kind === "agent" &&
              c.agent_id === agent.id &&
              c.readable !== false &&
              !c.archived_at,
          );
          const route = channel ? agentThreadPath(spaceId, channel.id) : null;
          return {
            id: "agent:" + agent.id,
            title: agent.name,
            icon: null,
            face: <WorkbenchBotProfile agent={agent} />,
            keywords: [agent.engine, agent.description].join(" "),
            onOpen: (event) =>
              route ? openSidebarRoute(route, onOpen, event) : requestAgentSettings(agent.id),
            actions: () => (
              <>
                {route && <OpenElsewhere route={route} onOpen={onOpen} />}
                <MenuItem
                  icon={Settings2}
                  label="Agent settings"
                  onSelect={() => requestAgentSettings(agent.id)}
                />
              </>
            ),
          };
        }),
    ],
  });

  return (
    <>
      <NewAgentDialogOpen open={addingBot} onOpenChange={setAddingBot} spaceId={spaceId} />
      {controls.dialog}
      <WorkbenchSidebar
        focusWorkspacesRef={focusWorkspacesRef}
        checklist={
          <WorkbenchOnboarding
            slot="checklist"
            worktreeCount={trees.rows.reduce((n, r) => n + r.worktrees.length, 0)}
            onOpen={onOpen}
          />
        }
        sections={sections}
        state={state}
        onChange={(next) => preferences.set(scope, next)}
      />
      {rename && (
        <RenameItemDialog
          title="Rename tab"
          initialName={rename.name}
          onConfirm={async (name) => rename.save(name)}
          onClose={() => setRename(undefined)}
        />
      )}
      {creating && repos.some((r) => r.id === creating.id && r.path === creating.path) && (
        <WorktreeDialog
          account={account}
          repo={creating}
          onClose={() => setCreating(undefined)}
          onCreated={(tree) => {
            setCreating(undefined);
            trees.refresh();
            if (desktop && mounted.current && spaceWindow().spaceId === spaceId) {
              requestWorkspace.run(scope, {
                kind: "new",
                projectId: creating.id,
                folder: tree.path,
              });
            }
          }}
        />
      )}
    </>
  );
}

export function WorkbenchViews({
  onOpen,
  sessions = [],
  sessionsNotice,
}: {
  onOpen: Open;
  sessions?: readonly SessionRow[];
  sessionsNotice?: ReactNode;
}) {
  const { account, profile, windowId } = useNavigationOwner();
  const identity = useSpaceWindowStore((s) => s.identity);
  const side = useWorkspaceStore((s) => s.side);
  const space = useWindowSpace();
  const scope = navigationKey(account, profile, windowId, identity.spaceId);
  if (side !== identity.key || (identity.spaceId && space?.id !== identity.spaceId)) return null;
  return (
    <WorkbenchList
      sessions={sessions}
      sessionsNotice={sessionsNotice}
      key={scope}
      account={account}
      scope={scope}
      space={space}
      onOpen={onOpen}
    />
  );
}
