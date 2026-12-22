import { useListCommands } from "./use_list_commands";
import { useWorkspaceCards } from "./workspaces/workspace_cards";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  requestWorkspace,
  useWorkspaceCatalog,
  workspaceRouteId,
  worktreesChanged,
} from "./workspaces/catalog";
import { useWorkspacesSection } from "./WorkspacesSection";
import {
  type DragEvent,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { Pencil, Plus, Trash2 } from "lucide-react";
import { BotIcon, ConfirmDeleteDialog, IconButton, MenuItem, notify } from "@misty/ui";
import { activeLayoutView, useWorkspaceStore, type WorkspaceView } from "@/features/app-windows";
import {
  botWorkspaceId,
  useBotsStore,
  useSessionRegistry,
  type BotRecord,
  type UnifiedSessionStatus,
} from "@/features/sessions";
import { BotEditorDialog } from "./BotEditorDialog";
import { WorkspaceThreadDialog } from "./workspaces/WorkspaceThreadDialog";
import {
  useWorkspaceThreadsStore,
  type WorkspaceThread,
} from "@/features/sessions/workspace_threads_store";
import { remoteBotPath, remoteBotRouteId } from "./bot_registry";
import { invoke } from "@/native/invoke";
import { globalScopeKey, useNavigationOwner } from "@/desktop/shell/DesktopLayout/shell_modes";
import { openWorkPage } from "@/desktop/shell/DesktopLayout/space_navigation";
import { WorkbenchOnboarding } from "./WorkbenchOnboarding";
import { WorkspaceAgentGroups } from "./WorkspaceAgentGroups";
import { buildActivityGroups } from "./activity_sessions";
import { WorkSidebarList } from "./WorkSidebarList";
import { WorktreeDialog } from "./WorktreeDialog";
import { workspacePath } from "./workspaces/catalog";
import {
  updateLocalRepository,
  useRepositoryRegistry,
  type LocalRepositoryEntry,
} from "./repository_registry";
import { HostPickerDialog } from "./HostPicker";
import { admitLocalFolder, CloneRepositoryDialog } from "./RepositoryTreeSection";
import { isScriptConfigTrusted, trustScriptConfig } from "./script_trust";
import { ScriptTrustDialog, type ScriptTrustPrompt } from "./ScriptTrustDialog";
import { failureText, revealWorktree, useWorktrees, type LinkedRepository } from "./worktrees";

type Open = (view: WorkspaceView) => void;

interface RepoScriptConfig {
  sourceFile?: string | null;
  sha256?: string | null;
  scripts?: { setup?: string | null; dev?: string | null; settle?: string | null };
}

type PendingWorktreeHook = ScriptTrustPrompt & { worktreePath: string };

function WorkbenchList({
  account,
  scope,
  onOpen,
}: {
  account: string;
  scope: string;
  onOpen: Open;
}) {
  const layout = useWorkspaceStore((s) => s.layout);
  const current = activeLayoutView(layout);
  const [cloning, setCloning] = useState(false);
  const [hostRepo, setHostRepo] = useState<LocalRepositoryEntry | null>(null);
  const [creating, setCreating] = useState<LinkedRepository>();
  const [pendingHook, setPendingHook] = useState<PendingWorktreeHook | null>(null);
  const [runningHook, setRunningHook] = useState(false);
  const desktop = hasTauriInternals();
  useListCommands(scope, desktop, true);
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
  const mounted = useRef(false);
  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  async function visitFolder(path: string) {
    if (!mounted.current) return;
    try {
      await revealWorktree(account, path);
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

  const [botDialogOpen, setBotDialogOpen] = useState(false);
  const [editingBot, setEditingBot] = useState<BotRecord | null>(null);
  const [threadDialog, setThreadDialog] = useState<{
    workspaceId: string;
    workspaceName: string;
    isGit: boolean;
    existing?: WorkspaceThread | null;
  } | null>(null);
  const botsById = useBotsStore((s) => s.botsById);
  const hydrateBots = useBotsStore((s) => s.hydrate);
  const upsertBot = useBotsStore((s) => s.upsertBot);
  const deleteBot = useBotsStore((s) => s.deleteBot);
  const sessionsById = useSessionRegistry((s) => s.sessionsById);
  const hydrateSessions = useSessionRegistry((s) => s.hydrate);

  useEffect(() => {
    void hydrateBots(account || "local");
    void hydrateSessions(account || "local");
  }, [account, hydrateBots, hydrateSessions]);

  const botList = useMemo(
    () =>
      Object.values(botsById)
        .filter((b) => !b.archived)
        .sort((a, b) => b.updatedAt - a.updatedAt),
    [botsById],
  );

  const botStatusMap = useMemo(() => {
    const map = new Map<string, UnifiedSessionStatus>();
    for (const bot of botList) {
      map.set(bot.sessionId, sessionsById[bot.sessionId]?.status ?? "idle");
    }
    return map;
  }, [botList, sessionsById]);

  // Reconcile live workspace agent sessions into the authoritative SessionRegistry
  useEffect(() => {
    const reg = useSessionRegistry.getState();
    for (const entry of catalog.items) {
      if (entry.archived) continue;
      const card = cards.get(entry.id);
      if (!card?.sessions.length) continue;
      reg.reconcileLiveTerminals(
        entry.id,
        entry.name,
        card.branch ?? "default",
        card.sessions.map((s) => ({
          id: s.id,
          agent: s.agent,
          state: s.state,
          title: s.label,
        })),
      );
    }
  }, [cards, catalog.items]);

  const { groups, count, workspaceCounts } = useMemo(
    () =>
      buildActivityGroups({
        catalog,
        cards,
        sessionsById,
        bots: botList,
        botStatuses: botStatusMap,
      }),
    [botList, botStatusMap, cards, catalog, sessionsById],
  );

  const [deleteTarget, setDeleteTarget] = useState<{
    title: string;
    what: string;
    onConfirm(): void;
  } | null>(null);

  const workspacesSection = useWorkspacesSection({
    account,
    scope,
    repos,
    trees: trees.rows,
    onRefreshTrees: trees.refresh,
    catalog,
    current: current ?? undefined,
    cards,
    workspaceCounts,
    onOpen,
    onVisitFolder: visitFolder,
    onCreateWorktree: setCreating,
    onOpenClone: () => setCloning(true),
    onPickHost: setHostRepo,
    onRequestDelete: setDeleteTarget,
    onNewThread: (workspaceId, workspaceName, isGit) =>
      setThreadDialog({ workspaceId, workspaceName, isGit, existing: null }),
    onRenameThread: (workspaceId, workspaceName, isGit, existing) =>
      setThreadDialog({ workspaceId, workspaceName, isGit, existing }),
  });

  const activity = {
    id: "activity",
    title: "Activity",
    rows: [],
    notice: (
      <WorkspaceAgentGroups
        activeId={workspaceRouteId(current?.route)}
        scope={scope}
        groups={groups}
        onOpen={onOpen}
      />
    ),
  };

  const activeRouteId = workspaceRouteId(current?.route);
  const botsSection = {
    id: "bots",
    title: "Bots",
    tools: (
      <IconButton
        label="New Bot"
        size="md"
        onClick={() => {
          setEditingBot(null);
          setBotDialogOpen(true);
        }}
      >
        <Plus className="h-4 w-4" />
      </IconButton>
    ),
    rows: botList.map((bot) => {
      const status = botStatusMap.get(bot.sessionId) ?? "idle";
      const wsId = botWorkspaceId(bot.botId);
      return {
        id: wsId,
        title: bot.name,
        detail: `${bot.provider} on ${bot.deviceName || bot.deviceId}`,
        icon: (
          <BotIcon
            state={status}
            seed={bot.botId}
            variant={bot.avatar ?? undefined}
            className="h-5 w-5"
          />
        ),
        current: activeRouteId === wsId || remoteBotRouteId(current?.route) === bot.botId,
        statusDot:
          status === "needs_you"
            ? ("waiting" as const)
            : status === "working"
              ? ("running" as const)
              : ("idle" as const),
        onOpen: () => openWorkPage(remoteBotPath(bot.botId), onOpen),
        actions: () => (
          <>
            <MenuItem
              icon={Pencil}
              label="Edit Bot"
              onSelect={() => {
                setEditingBot(bot);
                setBotDialogOpen(true);
              }}
            />
            <MenuItem
              icon={Trash2}
              label="Delete Bot"
              danger
              onSelect={() => {
                setDeleteTarget({
                  title: `Delete “${bot.name}”?`,
                  what: "This permanently deletes this Bot and removes it from your Work list.",
                  onConfirm: () => {
                    void deleteBot(bot.botId).catch((err: unknown) =>
                      notify({ tone: "error", message: failureText(err) }),
                    );
                  },
                });
              }}
            />
          </>
        ),
      };
    }),
  };

  return (
    <div
      className="flex min-h-0 flex-1 flex-col"
      onDragOver={(event) => {
        if (desktop && event.dataTransfer?.types?.includes("Files")) event.preventDefault();
      }}
      onDrop={handleDrop}
    >
      <BotEditorDialog
        open={botDialogOpen}
        account={account || "local"}
        existing={editingBot}
        onSave={async (input) => {
          const saved = await upsertBot(input);
          openWorkPage(workspacePath(null, botWorkspaceId(saved.botId)), onOpen);
        }}
        onDelete={async (botId) => {
          await deleteBot(botId);
        }}
        onClose={() => {
          setBotDialogOpen(false);
          setEditingBot(null);
        }}
      />
      <ConfirmDeleteDialog
        open={Boolean(deleteTarget)}
        onOpenChange={(open) => {
          if (!open) setDeleteTarget(null);
        }}
        title={deleteTarget?.title ?? "Delete workspace?"}
        what={deleteTarget?.what ?? "This removes the workspace entry from Misty."}
        confirmLabel="Delete"
        onConfirm={async () => {
          deleteTarget?.onConfirm();
          setDeleteTarget(null);
        }}
      />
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
      <WorkspaceThreadDialog
        open={Boolean(threadDialog)}
        workspaceName={threadDialog?.workspaceName ?? ""}
        isGit={Boolean(threadDialog?.isGit)}
        existing={threadDialog?.existing}
        onSave={async ({ name, gitBranch }) => {
          if (!threadDialog) return;
          const store = useWorkspaceThreadsStore.getState();
          if (threadDialog.existing) {
            await store.renameThread(threadDialog.workspaceId, threadDialog.existing.id, name);
          } else {
            await store.createThread(threadDialog.workspaceId, { name, gitBranch });
          }
        }}
        onClose={() => setThreadDialog(null)}
      />
      <WorkSidebarList
        checklist={
          <WorkbenchOnboarding
            slot="checklist"
            worktreeCount={trees.rows.reduce((n, r) => n + r.worktrees.length, 0)}
            onOpen={onOpen}
          />
        }
        workspaces={workspacesSection}
        activity={activity}
        bots={botsSection}
        activityCount={count}
      />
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

export function WorkbenchViews({ onOpen }: { onOpen: Open }) {
  const { account, profile, windowId } = useNavigationOwner();
  const scope = globalScopeKey(account, profile, windowId);
  return (
    <WorkbenchList
      key={scope}
      account={account}
      scope={scope}
      onOpen={onOpen}
    />
  );
}
