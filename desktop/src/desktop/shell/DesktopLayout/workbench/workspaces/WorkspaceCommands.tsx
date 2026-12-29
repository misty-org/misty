import { requestArchive } from "./workspace_archive";
import { useWorkspaceGroups } from "./use_workspace_groups";
import { useWorktreeNavigation } from "./workspace_navigation_history";
import { useWorkspaceCards } from "./workspace_cards";
import { runCardAction } from "./workspace_card_actions";
import { startCreatedWorkspace } from "./workspace_start";
import { canArchiveWorkspace } from "./files/workspace_drafts";
import { useEffect, useLayoutEffect, useState, useMemo, useRef } from "react";
import { bindWorkspaceFolder, getWorkspaceFolders } from "./workspace_folder";
import { workspaceAt } from "@/desktop/shell/DesktopLayout/workbench/workspaces_helpers";
import { workspaceNavigationOrder } from "@misty/ui";
import { lazyPart } from "@/shared/lib/LazyPart";
import {
  activeLayoutView,
  setBrowserWebviewsSuspended,
  useWorkspaceStore,
  useSpaceWindowStore,
  type WorkspaceView,
} from "@/features/app-windows";
import { useTeamListResource } from "@/features/spaces";
import { useShortcutHandler } from "@/features/shortcuts";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { globalScopeKey, useNavigationOwner } from "@/desktop/shell/DesktopLayout/shell_modes";
import { defaults, preferences } from "@/desktop/shell/DesktopLayout/workbench/preferences";
import { revealDestination } from "@/desktop/shell/DesktopLayout/use_shell_navigation";
import {
  boardWidths,
  getWorkspaceCatalog,
  moveWorkspaceSelection,
  moveWorkspacesToSpace,
  createLocalWorkspace,
  updateLocalWorkspace,
  requestWorkspace,
  workspacePath,
  workspaceRouteId,
  useSpaceWorkspaces,
  useWorkspaceBoardButton,
  type WorkspaceIntent,
} from "./catalog";

const ExternalTrackerPanel = lazyPart(() =>
  import("./ExternalTrackerPanel").then((m) => m.ExternalTrackerPanel),
);
const WorkspaceMaintenancePanel = lazyPart(() =>
  import("./WorkspaceMaintenancePanel").then((m) => m.WorkspaceMaintenancePanel),
);
const RemoteFolderDialog = lazyPart(() =>
  import("./RemoteFolderDialog").then((m) => m.RemoteFolderDialog),
);
const WorkspaceSetup = lazyPart(() => import("./WorkspaceSetup").then((m) => m.WorkspaceSetup));
const WorkspaceBoard = lazyPart(() =>
  import("./workspace_switchers").then((m) => m.WorkspaceBoard),
);
const WorkspaceJumpPalette = lazyPart(() =>
  import("./workspace_switchers").then((m) => m.WorkspaceJumpPalette),
);

type Open = (view: WorkspaceView) => void;

export function WorkspaceCommands({ onOpen }: { onOpen: Open }) {
  const { account, profile, windowId } = useNavigationOwner();
  const identity = useSpaceWindowStore((s) => s.identity);
  const side = useWorkspaceStore((s) => s.side);
  if (!hasTauriInternals() || !identity || !account || side !== identity.key) return null;
  const scope = globalScopeKey(account, profile, windowId);
  return (
    <>
      <WorkspaceCommandsInScope
        key={scope}
        account={account}
        scope={scope}
        spaceId={identity.spaceId}
        onOpen={onOpen}
      />
      <RemoteFolderDialog account={account} />
    </>
  );
}

function WorkspaceCommandsInScope({
  account,
  scope,
  spaceId,
  onOpen,
}: {
  account: string;
  scope: string;
  spaceId: string | null;
  onOpen: Open;
}) {
  const mounted = useRef(false);
  const cancelCardAction = useRef<(() => void) | undefined>(undefined);
  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      cancelCardAction.current?.();
    };
  }, []);
  const [intent, setIntent] = useState<WorkspaceIntent>();
  useEffect(() => {
    setIntent(undefined);
  }, [spaceId]);
  const boardOpen = intent?.kind === "board";
  useLayoutEffect(() => {
    useWorkspaceBoardButton.setState({ scope, open: boardOpen });
    return () => {
      if (useWorkspaceBoardButton.getState().scope === scope)
        useWorkspaceBoardButton.setState({ scope: undefined, open: false });
    };
  }, [scope, boardOpen]);
  const overlaid = !!intent;
  useLayoutEffect(() => {
    if (!overlaid) return;
    setBrowserWebviewsSuspended(true, "workbench-workspaces");
    return () => setBrowserWebviewsSuspended(false, "workbench-workspaces");
  }, [overlaid]);
  const boardWidth = boardWidths.useEntry(scope);
  const catalog = useSpaceWorkspaces(scope);
  const { items, groupBy } = catalog;
  const activity = useWorkspaceCards(boardOpen || intent?.kind === "switch" ? scope : "", catalog);
  const resume = async (id: string, sessionId: string) => {
    const card = activity.get(id);
    const session = card?.sessions.find((row) => row.id === sessionId);
    if (card && session && (await card.reveal(session)) && mounted.current) visit(id);
  };
  const sidebar = preferences.useEntry(scope) ?? defaults;
  const current = useWorkspaceStore((s) => workspaceRouteId(activeLayoutView(s.layout)?.route));
  const editing = intent?.kind === "edit" ? items.find((item) => item.id === intent.id) : undefined;
  const active = items.find((item) => item.id === current && !item.archived);
  const available = useTeamListResource(spaceId ?? "").data;
  const projects = useMemo(
    () => (available ?? []).filter((p) => p.space_id === spaceId && !p.archived_at),
    [available, spaceId],
  );
  useEffect(
    () =>
      requestWorkspace.listen((target, next) => {
        if (scope !== target) return;
        cancelCardAction.current?.();
        if (next.kind === "card") {
          if (!items.some((item) => item.id === next.id && !item.archived)) return;
          cancelCardAction.current = runCardAction(
            scope,
            account,
            next,
            () => mounted.current,
            () => {
              setIntent(undefined);
              revealDestination(workspacePath(spaceId, next.id), onOpen);
            },
          );
          return;
        }
        if (next.kind === "resumeTask") {
          if (
            spaceId &&
            projects.some((item) => item.id === next.projectId) &&
            items.some(
              (item) =>
                item.id === next.id &&
                !item.archived &&
                item.projectId === next.projectId &&
                item.taskId === next.taskId,
            )
          ) {
            setIntent(undefined);
            revealDestination(workspacePath(spaceId, next.id), onOpen);
          }
          return;
        }
        if (next.kind === "new" && next.folder && !next.isolated) {
          const existing = workspaceAt(
            items.filter((item) => !item.archived),
            getWorkspaceFolders(scope),
            next.folder,
          );
          if (existing) {
            setIntent(undefined);
            revealDestination(workspacePath(spaceId, existing.id), onOpen);
            return;
          }
        }
        setIntent((previous) =>
          next.kind === "board" && previous?.kind === next.kind ? undefined : next,
        );
      }),
    [scope, account, spaceId, projects, items, onOpen],
  );
  const activeId = active?.id;
  const tree = useWorkspaceGroups(scope, catalog, activeId, !intent);
  useEffect(() => {
    if (!activeId) return;
    const entry = getWorkspaceCatalog(scope).items.find((item) => item.id === activeId);
    if (entry && !entry.sleeping && entry.visitedAt && Date.now() - entry.visitedAt < 2_000) return;
    updateLocalWorkspace(scope, activeId, { visitedAt: Date.now(), sleeping: false });
  }, [activeId, scope]);
  useEffect(() => {
    if (intent?.kind === "edit" && !editing) setIntent(undefined);
  }, [intent, editing]);
  const close = () => setIntent(undefined);
  function visit(id: string) {
    close();
    revealDestination(workspacePath(spaceId, id), onOpen);
  }
  const visible = useMemo(
    () => workspaceNavigationOrder(tree.ordered, groupBy, projects, sidebar),
    [tree, groupBy, projects, sidebar],
  );
  useWorktreeNavigation(activeId, visible, !intent, visit);
  function move(delta: number) {
    if (!visible.length) return false;
    const index = visible.findIndex((item) => item.id === current);
    const next =
      index < 0
        ? delta === 1
          ? 0
          : visible.length - 1
        : (index + delta + visible.length) % visible.length;
    visit(visible[next]!.id);
  }
  useShortcutHandler(
    "workspace.open_board",
    () => setIntent((current) => (current?.kind === "board" ? undefined : { kind: "board" })),
    !intent || intent.kind === "board",
  );
  useShortcutHandler("workspace.new_local", () => setIntent({ kind: "new" }), !intent);
  useShortcutHandler("workspace.jump_local", () => setIntent({ kind: "switch" }), !intent);
  useShortcutHandler("workspace.previous_local", () => move(-1), !intent);
  useShortcutHandler("workspace.next_local", () => move(1), !intent);
  useShortcutHandler(
    "workspace.rename_local",
    () => {
      if (active) setIntent({ kind: "edit", id: active.id });
    },
    !intent && !!active,
  );
  useShortcutHandler(
    "workspace.archive_local",
    () => {
      if (active)
        void requestArchive(
          scope,
          active,
          () =>
            mounted.current &&
            active.id ===
              workspaceRouteId(activeLayoutView(useWorkspaceStore.getState().layout)?.route),
        );
    },
    !intent && !!active,
  );
  if (!intent || (intent.kind === "edit" && !editing)) return null;
  if (intent.kind === "trackers")
    return (
      <ExternalTrackerPanel
        scope={scope}
        personal={!spaceId}
        onVisit={visit}
        onCreate={(suggestedName, trackerRef) =>
          setIntent({ kind: "new", suggestedName, trackerRef })
        }
        onClose={close}
      />
    );
  if (intent.kind === "maintenance")
    return (
      <WorkspaceMaintenancePanel
        account={account}
        scope={scope}
        entries={items}
        projects={projects}
        active={activeId}
        pinned={sidebar.pinned}
        onOpen={visit}
        onInspector={() => {
          close();
        }}
        onBoard={() => setIntent({ kind: "board" })}
        onClose={close}
      />
    );
  if (intent.kind === "board")
    return (
      <WorkspaceBoard
        activity={activity}
        onOpenSession={(id, session) => void resume(id, session)}
        entries={items}
        projects={projects}
        current={current}
        onClose={close}
        onOpen={visit}
        pinned={sidebar.pinned.filter((id) => id.startsWith("local:")).map((id) => id.slice(6))}
        width={boardWidth}
        onResize={(width) => boardWidths.set(scope, width)}
        onCreate={(initialStatus) => setIntent({ kind: "new", initialStatus })}
        onEdit={(id) => setIntent({ kind: "edit", id })}
        onMove={(ids, to, before) => moveWorkspaceSelection(scope, ids, to, before)}
        onArchive={(id) => {
          if (canArchiveWorkspace(scope, id)) updateLocalWorkspace(scope, id, { archived: true });
        }}
        onPin={(id) => {
          const row = "local:" + id;
          preferences.set(scope, (previous = defaults) => ({
            ...previous,
            pinned: previous.pinned.includes(row)
              ? previous.pinned.filter((item) => item !== row)
              : [...previous.pinned, row],
          }));
        }}
      />
    );
  if (intent.kind === "switch")
    return (
      <WorkspaceJumpPalette
        activity={activity}
        onOpenSession={(id, session) => void resume(id, session)}
        entries={items}
        projects={projects}
        current={current}
        onOpen={visit}
        onRestore={(id) => {
          moveWorkspacesToSpace(scope, [id], spaceId);
          visit(id);
        }}
        onCreate={(suggestedName) => setIntent({ kind: "new", suggestedName })}
        onClose={close}
      />
    );
  return (
    <WorkspaceSetup
      scope={scope}
      account={account}
      spaceId={spaceId}
      initialStatus={intent.kind === "new" ? intent.initialStatus : undefined}
      initialProjectId={intent.kind === "new" ? intent.projectId : undefined}
      initialFolder={intent.kind === "new" ? intent.folder : undefined}
      newWorktree={intent.kind === "new" && intent.isolated}
      repositorySource={intent.kind === "new" ? intent.repositorySource : undefined}
      key={editing?.id ?? "new"}
      entries={items}
      projects={projects}
      editing={editing}
      suggestedName={intent.kind === "new" ? intent.suggestedName : undefined}
      onClose={close}
      onSave={(draft, folder, start) => {
        if (editing) {
          bindWorkspaceFolder(scope, editing.id, folder);
          updateLocalWorkspace(scope, editing.id, { ...draft, lastActivityAt: Date.now() });
          close();
        } else {
          const taskId =
            intent.kind === "new" && draft.projectId === intent.projectId
              ? intent.taskId
              : undefined;
          const id = createLocalWorkspace(
            scope,
            draft,
            taskId,
            intent.kind === "new" ? intent.trackerRef : undefined,
          );
          if (folder) bindWorkspaceFolder(scope, id, folder);
          visit(id);
          void startCreatedWorkspace(scope, id, folder, start, () => mounted.current);
        }
      }}
    />
  );
}
