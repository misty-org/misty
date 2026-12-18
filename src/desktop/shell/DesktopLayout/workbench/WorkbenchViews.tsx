import { useListCommands } from "./use_list_commands";
import { useWorkspaceCards } from "./workspaces/workspace_cards";
import { OpenElsewhere } from "./ProjectRow";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { requestWorkspace, useWorkspaceCatalog, worktreesChanged } from "./workspaces/catalog";
import { workspaceSections } from "./workspaces/WorkspaceSections";
import {
  type DragEvent,
  type ReactNode,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { Pencil, Plus, Settings2 } from "lucide-react";
import {
  IconButton,
  MenuItem,
  RenameItemDialog,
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
  useWorkspaceStore,
  workspaceSurfaceFromRoute,
  type WorkspaceView,
} from "@/features/app-windows";
import { useSpaceConversationList, useWindowSpace, type Space } from "@/features/spaces";
import { invoke } from "@/native/invoke";
import { defaults, preferences } from "./preferences";
import { requestAgentSettings } from "@/shared/lib/open_agent_settings";
import { WorkspaceTabIcon } from "@/desktop/shell/DesktopLayout/WorkspaceTabIcon";
import {
  globalPagePath,
  globalScopeKey,
  useNavigationOwner,
} from "@/desktop/shell/DesktopLayout/shell_modes";
import { openNewTab, openSidebarRoute } from "@/desktop/shell/DesktopLayout/space_navigation";
import { revealDestination } from "@/desktop/shell/DesktopLayout/use_shell_navigation";
import { WorkbenchOnboarding } from "./WorkbenchOnboarding";
import { WorkbenchBotProfile } from "./WorkbenchBotProfile";
import { WorkbenchBotTools } from "./WorkbenchBotTools";
import { WorktreeDialog } from "./WorktreeDialog";
import {
  updateLocalRepository,
  useRepositoryRegistry,
  type LocalRepositoryEntry,
} from "./repository_registry";
import { HostPickerDialog } from "./HostPicker";
import {
  admitLocalFolder,
  CloneRepositoryDialog,
  useRepositoryTreeSection,
} from "./RepositoryTreeSection";
import { isScriptConfigTrusted, trustScriptConfig } from "./script_trust";
import { ScriptTrustDialog, type ScriptTrustPrompt } from "./ScriptTrustDialog";
import { failureText, revealWorktree, useWorktrees, type LinkedRepository } from "./worktrees";

type SessionRow = Pick<WorkbenchRow, "id" | "title"> & {
  agentId?: string | null;
  current: boolean;
  content: ReactNode;
};
type Open = (view: WorkspaceView) => void;
type Rename = { name: string; save(name: string): void };

interface RepoScriptConfig {
  sourceFile?: string | null;
  sha256?: string | null;
  scripts?: { setup?: string | null; dev?: string | null; settle?: string | null };
}

type PendingWorktreeHook = ScriptTrustPrompt & { worktreePath: string };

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
  const [cloning, setCloning] = useState(false);
  const [hostRepo, setHostRepo] = useState<LocalRepositoryEntry | null>(null);
  const [rename, setRename] = useState<Rename>();
  const [creating, setCreating] = useState<LinkedRepository>();
  const [pendingHook, setPendingHook] = useState<PendingWorktreeHook | null>(null);
  const [runningHook, setRunningHook] = useState(false);
  const desktop = hasTauriInternals();
  const focusWorkspacesRef = useListCommands(scope, desktop, true);
  const catalog = useWorkspaceCatalog(desktop ? scope : undefined);
  const repos = useRepositoryRegistry(scope);
  const gitRepos = useMemo<LinkedRepository[]>(
    () =>
      repos
        .filter((repo) => repo.isGit)
        .map((repo) => ({ id: repo.id, name: repo.name, path: repo.path })),
    [repos],
  );
  const trees = useWorktrees(account, gitRepos);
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
    if (!mounted.current) return;
    try {
      if (show) await revealWorktree(account, path);
      else {
        await openLinkedTerminal(scope, path);
        if (mounted.current) revealDestination(globalPagePath("terminal"), onOpen);
      }
    } catch (error) {
      if (mounted.current) notify({ tone: "error", message: failureText(error) });
    }
  }

  async function runWorktreeSetupHook(repoRoot: string, worktreePath: string) {
    setRunningHook(true);
    try {
      await invoke("project_misty_json_on_worktree_create", { repoRoot, worktreePath });
    } catch (error) {
      if (mounted.current) notify({ tone: "error", message: failureText(error) });
    } finally {
      if (mounted.current) setRunningHook(false);
    }
  }

  async function maybeRunSetupHook(repoRoot: string, worktreePath: string) {
    if (!desktop) return;
    try {
      const cfg = await invoke<RepoScriptConfig | null>("project_misty_json_read", {
        folder: repoRoot,
      });
      const setup = cfg?.scripts?.setup?.trim();
      const file = cfg?.sourceFile?.trim() || "misty.json";
      const sha256 = cfg?.sha256?.trim();
      if (!setup || !sha256) return;
      if (isScriptConfigTrusted(scope, repoRoot, file, sha256)) {
        await runWorktreeSetupHook(repoRoot, worktreePath);
      } else if (mounted.current) {
        setPendingHook({
          repoPath: repoRoot,
          worktreePath,
          file,
          sha256,
          scriptName: "setup",
          command: setup,
        });
      }
    } catch {
      // Missing or invalid config should never block worktree creation.
    }
  }

  function handleDrop(event: DragEvent<HTMLDivElement>) {
    if (!desktop) return;
    const files = Array.from(event.dataTransfer?.files ?? []) as Array<File & { path?: string }>;
    const droppedPaths = files
      .map((file) => file.path?.trim())
      .filter((p): p is string => Boolean(p));
    if (!droppedPaths.length) {
      const text = event.dataTransfer?.getData("text/plain")?.trim();
      if (text && (text.startsWith("/") || text.startsWith("~/"))) droppedPaths.push(text);
    }
    if (!droppedPaths.length) return;
    event.preventDefault();
    void Promise.all(droppedPaths.map((path) => admitLocalFolder(account, scope, path))).then(() =>
      trees.refresh(),
    );
  }

  const projectsSection = useRepositoryTreeSection({
    account,
    scope,
    repos,
    trees: trees.rows,
    treesBusy: trees.busy,
    onRefreshTrees: trees.refresh,
    catalog,
    current: current ?? undefined,
    cards,
    onOpen,
    onVisitFolder: visitFolder,
    onCreateWorktree: setCreating,
    onOpenClone: () => setCloning(true),
    onPickHost: setHostRepo,
  });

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
      ...workspaceSections(scope, null, catalog, [], current ?? undefined, onOpen, cards),
    );

  sections.push(projectsSection);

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
    <div
      className="flex min-h-0 flex-1 flex-col"
      onDragOver={(event) => {
        if (desktop && event.dataTransfer?.types?.includes("Files")) event.preventDefault();
      }}
      onDrop={handleDrop}
    >
      <NewAgentDialogOpen open={addingBot} onOpenChange={setAddingBot} spaceId={spaceId} />
      <CloneRepositoryDialog
        open={cloning}
        account={account}
        scope={scope}
        onClose={() => setCloning(false)}
        onCloned={() => trees.refresh()}
      />
      <HostPickerDialog
        open={Boolean(hostRepo)}
        title={hostRepo ? `Execution host for ${hostRepo.name}` : "Execution host"}
        selectedHostId={hostRepo?.executionHostId ?? "local"}
        onSelect={(executionHostId) => {
          if (hostRepo) updateLocalRepository(scope, hostRepo.id, { executionHostId });
        }}
        onClose={() => setHostRepo(null)}
      />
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
      {creating && gitRepos.some((r) => r.id === creating.id && r.path === creating.path) && (
        <WorktreeDialog
          account={account}
          repo={creating}
          onClose={() => setCreating(undefined)}
          onCreated={(tree) => {
            const parentRepo = creating;
            setCreating(undefined);
            trees.refresh();
            void maybeRunSetupHook(parentRepo.path, tree.path);
            if (desktop && mounted.current) {
              requestWorkspace.run(scope, {
                kind: "new",
                folder: tree.path,
              });
            }
          }}
        />
      )}
      <ScriptTrustDialog
        prompt={pendingHook}
        busy={runningHook}
        onCancel={() => setPendingHook(null)}
        onTrustAndRun={() => {
          if (!pendingHook) return;
          const hook = pendingHook;
          trustScriptConfig(scope, hook.repoPath, hook.file, hook.sha256);
          setPendingHook(null);
          void runWorktreeSetupHook(hook.repoPath, hook.worktreePath);
        }}
      />
    </div>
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
  const space = useWindowSpace();
  const scope = globalScopeKey(account, profile, windowId);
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
