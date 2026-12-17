import {
  Bell,
  Bot,
  FolderOpen,
  FolderPlus,
  GitBranchPlus,
  Columns3,
  PanelRight,
  Hash,
  MessagesSquare,
  Smartphone,
  SquareTerminal,
} from "lucide-react";
import { ComingSoonPage } from "./ComingSoonPage";
import { ContinueInWorkbench } from "./ContinueInWorkbench";
import { useContext, useEffect, useLayoutEffect, useRef, useState } from "react";
import { BottomBarModeContext } from "./bottom_bar_open_context";
import { useNavigate } from "react-router-dom";
import {
  CountMark,
  EmptyState,
  ErrorState,
  FramedBar,
  FramedPage,
  NavRow,
  NavRowLabel,
  PaneLoading,
  RowGroupSection,
  Surface,
  Text,
  WorkbenchLanding,
  notify,
} from "@misty/ui";
import { noticesMuted, useMessageNotices } from "@/shared/lib/message_notices";
import {
  ModeTerminal,
  WorkbenchBotRooms,
  SkillsPage,
  openScratchTerminal,
  openTerminalFolder,
} from "@/features/agents";
import { PluginsPage, pluginScope } from "@/features/plugins";
import {
  useSpaceWindowStore,
  useWorkspaceViewFocused,
  useWorkspaceViewShown,
  type DesktopPage,
  type WorkspaceView,
} from "@/features/app-windows";
import {
  WorkbenchAutomationsPage,
  WorkbenchHandoff,
  WorkbenchTasksPage,
  WorkbenchThreadsPage,
  conversationName,
  conversationPath,
  spaceCan,
  spaceTasksPath,
  spaceChatPath,
  useSpaceConversationList,
  useSpaceEveryoneUnread,
  useWindowSpace,
  type Space,
} from "@/features/spaces";
import { useShortcutLabel } from "@/features/shortcuts";
import { directName, useAccountDirectory } from "@/features/spaces/messages";
import { useWorkspaceViewTitleSafe } from "@/shared/lib/workspace_title_port";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { showFloatingTerminal } from "./floating_terminal_open";
import { WorkspaceSimulator } from "./workbench/workspaces/WorkspaceSimulator";
import { WorkspaceHome } from "./workbench/workspaces/WorkspaceHome";
import {
  taskWorkspaceActions,
  repositoryWorkspaceActions,
} from "./workbench/workspaces/task_workspace";
import {
  requestWorkspace,
  workspaceRouteId,
  useWorkspaceCatalog,
} from "./workbench/workspaces/catalog";
import {
  globalPagePath,
  globalScopeKey,
  localPagePath,
  navigationKey,
  useNavigationOwner,
} from "./shell_modes";

function SpaceAutomations({
  spaceId,
  route,
  onEditingChange,
}: {
  spaceId: string;
  route: string;
  onEditingChange: (editing: boolean) => void;
}) {
  const navigate = useNavigate();
  const view = new URLSearchParams(route.split("?")[1]).get("view");
  return (
    <WorkbenchAutomationsPage
      spaceId={spaceId}
      mode={view === "workflows" || view === "runs" || view === "events" ? view : "schedules"}
      onModeChange={(next) =>
        navigate(
          localPagePath(spaceId, "automations") + (next === "schedules" ? "" : "?view=" + next),
        )
      }
      onEditingChange={onEditingChange}
    />
  );
}

function SpaceThreadsPage({ spaceId, route }: { spaceId: string; route: string }) {
  const navigate = useNavigate();
  return (
    <WorkbenchThreadsPage spaceId={spaceId} route={route} onNavigate={(next) => navigate(next)} />
  );
}

function TerminalPage({ scope }: { scope: string }) {
  const focused = useWorkspaceViewFocused();
  const navigation = useContext(BottomBarModeContext);
  const primary =
    focused && navigation?.mode === "terminal" && navigation.terminalHandoff?.scope === scope;
  return (
    <ModeTerminal
      scope={scope}
      tuiOnly
      titleSlot={primary ? navigation.terminalTitle : undefined}
      workbenchAction={<ContinueInWorkbench scope={scope} />}
    />
  );
}

export function ShellPage({ tab, page }: { tab: WorkspaceView; page: DesktopPage }) {
  const { account, profile, windowId } = useNavigationOwner();
  const id = useSpaceWindowStore((state) => state.identity.spaceId);
  const space = useWindowSpace();
  const shown = useWorkspaceViewShown();
  const navigate = useNavigate();
  const [roomBusy, setRoomBusy] = useState(false);
  const botRoom =
    page === "workbench" && hasTauriInternals()
      ? new URLSearchParams(tab.route.split("?")[1]).get("botRoom")
      : null;
  const [editingAutomation, setEditingAutomation] = useState(false);
  const scope =
    page === "workbench" ||
    page === "terminal" ||
    page === "agent-tasks" ||
    page === "activity" ||
    page === "plugins" ||
    page === "skills" ||
    page === "automations" ||
    page === "mobile"
      ? globalScopeKey(account, profile, windowId)
      : navigationKey(account, profile, windowId, id);
  const workspaceId =
    page === "workbench" && hasTauriInternals() ? workspaceRouteId(tab.route) : undefined;
  const simulator =
    page === "workbench" && new URLSearchParams(tab.route.split("?")[1]).has("simulator");
  const taskWorkspaces = page === "agent-tasks" && hasTauriInternals();
  const catalog = useWorkspaceCatalog(
    (workspaceId || taskWorkspaces) && account ? scope : undefined,
  );
  const local = catalog.items.find((item) => item.id === workspaceId);
  const handoff =
    page === "workbench" ? new URLSearchParams(tab.route.split("?")[1]).get("handoff") : null;
  useEffect(() => {
    if (!account || !shown) return;
    const onOpenPanel = (event: Event) => {
      const panelKey = (event as CustomEvent<{ panelKey?: string }>).detail?.panelKey;
      if (panelKey) navigate(globalPagePath("plugins") + "?panel=" + encodeURIComponent(panelKey));
    };
    window.addEventListener("misty:open-plugin-panel", onOpenPanel);
    return () => window.removeEventListener("misty:open-plugin-panel", onOpenPanel);
  }, [account, shown, id, navigate]);
  useWorkspaceViewTitleSafe(
    tab.id,
    {
      terminal: "Shell",
      workbench: simulator
        ? "Simulator"
        : botRoom
          ? "Bot groups"
          : handoff
            ? "Private request"
            : (local?.name ?? "Work"),
      activity: "Activity",
      plugins: "Plugins",
      skills: "Skills",
      automations: "Automations",
      "agent-tasks": "Tasks",
      "agent-threads": "Agent threads",
      mobile: "Mobile",
    }[page],
  );
  if (!shown && !(botRoom && roomBusy) && !(page === "automations" && editingAutomation))
    return null;
  const tabPath = tab.route.split(/[?#]/)[0];
  const validPath = tabPath === localPagePath(id, page) || tabPath === globalPagePath(page);
  if (
    !account ||
    ((page === "agent-threads" || botRoom) && (!id || space?.id !== id)) ||
    (!space && page === "automations") ||
    (id && !space && tabPath !== globalPagePath(page)) ||
    !validPath
  ) {
    return <EmptyState title="This page isn’t available in this Space" />;
  }
  return (
    <Surface tone="page" className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      {page === "mobile" ? (
        <ComingSoonPage
          title="Mobile"
          icon={Smartphone}
          line="Pair your phone with Misty Desktop via QR code and manage connected devices."
        />
      ) : page === "skills" ? (
        <SkillsPage key={scope} scope={scope} />
      ) : page === "automations" && space ? (
        <SpaceAutomations
          key={scope}
          spaceId={space.id}
          route={tab.route}
          onEditingChange={setEditingAutomation}
        />
      ) : page === "agent-threads" && id && space?.id === id ? (
        <SpaceThreadsPage key={scope} spaceId={id} route={tab.route} />
      ) : page === "agent-tasks" ? (
        <WorkbenchTasksPage
          key={scope}
          spaceId={tabPath === globalPagePath("agent-tasks") ? "" : (space?.id ?? "")}
          onExternalIssues={
            taskWorkspaces && account
              ? () => requestWorkspace.run(scope, { kind: "trackers" })
              : undefined
          }
          workspaceFor={taskWorkspaces ? taskWorkspaceActions(scope, catalog) : undefined}
          startRepositoryWorkspace={
            taskWorkspaces ? repositoryWorkspaceActions(scope, catalog) : undefined
          }
        />
      ) : page === "plugins" ? (
        <PluginsPage key={scope} scope={pluginScope(account, profile, id)} route={tab.route} />
      ) : page === "terminal" ? (
        <TerminalPage scope={scope} />
      ) : simulator ? (
        <WorkspaceSimulator key={scope} scope={scope} spaceId={id} route={tab.route} />
      ) : botRoom && id ? (
        <WorkbenchBotRooms
          key={scope}
          account={account}
          profile={profile}
          spaceId={id}
          roomId={botRoom}
          onBusyChange={setRoomBusy}
          onOpen={(next) => navigate(localPagePath(id, "workbench") + "?botRoom=" + next)}
        />
      ) : handoff && id ? (
        <WorkbenchHandoff id={handoff} spaceId={id} />
      ) : workspaceId ? (
        <WorkspaceHome key={scope} id={workspaceId} scope={scope} space={space} tabId={tab.id} />
      ) : page === "workbench" ? (
        <Workbench key={scope} scope={scope} space={space} />
      ) : (
        <Activity key={scope} space={space} account={account} />
      )}
    </Surface>
  );
}

function Workbench({ space, scope }: { space?: Space; scope: string }) {
  const navigate = useNavigate();
  const mounted = useRef(false);
  const [opening, setOpening] = useState(false);
  const desktop = hasTauriInternals();
  const createLabel = useShortcutLabel("workspace.new_local");
  const previousLabel = useShortcutLabel("workspace.previous_local");
  const nextLabel = useShortcutLabel("workspace.next_local");
  const tabLabel = useShortcutLabel("workspace.new_tab");
  const spaceLabel = useShortcutLabel("app.switch_space");
  const modeLabel = useShortcutLabel("app.previous_mode");
  useLayoutEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);
  async function startTerminal(pick: boolean) {
    if (opening || !desktop) return;
    setOpening(true);
    try {
      const launch = pick ? openTerminalFolder : openScratchTerminal;
      const id = await launch(scope, () => mounted.current);
      if (id && mounted.current) showFloatingTerminal.run(scope);
    } catch (error) {
      if (mounted.current)
        notify({
          tone: "error",
          message:
            error instanceof Error
              ? error.message
              : typeof error === "string"
                ? error
                : "Couldn’t start the local terminal.",
        });
    } finally {
      if (mounted.current) setOpening(false);
    }
  }
  const openTasks = {
    label: "Open tasks",
    icon: FolderOpen,
    onClick: () => navigate(globalPagePath("agent-tasks")),
  };
  const mayCreate = space && spaceCan(space, "projects.create");
  const create = {
    label: "Create workspace",
    icon: GitBranchPlus,
    onClick: () => requestWorkspace.run(scope, { kind: "new" }),
  };
  const switchWorkspace = {
    label: "Switch workspace",
    icon: GitBranchPlus,
    onClick: () => requestWorkspace.run(scope, { kind: "switch" }),
  };
  const workspaces = [
    switchWorkspace,
    {
      label: "Workspace board",
      icon: Columns3,
      onClick: () => requestWorkspace.run(scope, { kind: "board" }),
    },
    {
      label: "Workspace inspector",
      icon: PanelRight,
      onClick: () => requestWorkspace.run(scope, { kind: "inspector" }),
    },
  ];
  return (
    <WorkbenchLanding
      desktopActions={desktop}
      description={
        desktop
          ? "Select a workspace from the sidebar to begin."
          : space
            ? "Select a workspace from the sidebar to begin."
            : "Choose an agent to get started."
      }
      localActions={
        desktop
          ? [
              {
                label: "New terminal",
                icon: SquareTerminal,
                disabled: opening,
                onClick: () => void startTerminal(false),
              },
              {
                label: "Open folder",
                icon: FolderOpen,
                disabled: opening,
                onClick: () => void startTerminal(true),
              },
            ]
          : undefined
      }
      actions={
        space
          ? [
              mayCreate
                ? {
                    label: "Add board",
                    icon: FolderPlus,
                    onClick: () =>
                      navigate(spaceTasksPath(space.id, new URLSearchParams({ newProject: "1" }))),
                  }
                : openTasks,
              create,
            ]
          : desktop
            ? [openTasks, create]
            : [openTasks]
      }
      moreActions={
        space
          ? [openTasks, ...(desktop ? workspaces : [])]
          : desktop
            ? workspaces
            : undefined
      }
      shortcuts={
        desktop
          ? [
              { label: "Create workspace", keys: createLabel },
              { label: "Move up workspace", keys: previousLabel },
              { label: "Move down workspace", keys: nextLabel },
            ]
          : [
              { label: "New tab", keys: tabLabel },
              { label: "Switch Space", keys: spaceLabel },
              { label: "Previous tab", keys: modeLabel },
            ]
      }
    />
  );
}

function Activity({ space, account }: { space?: Space; account: string }) {
  const navigate = useNavigate();
  const team = space && !space.is_personal ? space : undefined;
  const { data, error } = useSpaceConversationList(team?.id ?? "");
  const everyone = useSpaceEveryoneUnread(team?.id ?? "");
  const notices = useMessageNotices((state) => state.value);
  const directory = useAccountDirectory(account);
  const entries = team
    ? [
        {
          label: team.general_channel_name || "general",
          count: noticesMuted(notices, team.id, "") ? 0 : everyone,
          route: spaceChatPath(team.id),
        },
        ...(data ?? [])
          .filter(
            (c) =>
              !c.archived_at &&
              c.readable !== false &&
              c.kind !== "voice" &&
              !noticesMuted(notices, team.id, c.id),
          )
          .map((c) => ({
            label: conversationName(c, account),
            count: c.unread_count ?? 0,
            route: conversationPath(team.id, c),
          })),
      ]
    : [
        {
          label: "Friend requests",
          count: directory.friends?.incoming.length ?? 0,
          route: "/home/friends",
        },
        ...(directory.conversations ?? []).map((c) => ({
          label: directName(c, account),
          count: c.last_seq - c.read_seq,
          route: "/home/messages/" + encodeURIComponent(c.id),
        })),
      ];
  const unread = entries.filter((item) => item.count > 0);
  const Icon = team ? Hash : MessagesSquare;
  const failed = team ? Boolean(error) : Boolean(directory.error);
  const loading = team ? !data : !directory.conversations;
  return (
    <FramedPage
      toolbar={
        <FramedBar
          start={
            <Text as="h1" size="control" weight="semibold" tone="bright">
              Activity
            </Text>
          }
        />
      }
    >
      {failed ? (
        <ErrorState title="Activity couldn’t load" />
      ) : loading ? (
        <PaneLoading label="Loading activity" />
      ) : unread.length ? (
        <div className="misty-scrollbar-stable mx-auto flex min-h-0 w-full max-w-3xl flex-1 flex-col gap-3 overflow-y-auto px-6 py-5">
          <RowGroupSection title="Unread" count={unread.length}>
            {unread.map((item) => (
              <NavRow tone="page" key={item.route} onClick={() => navigate(item.route)}>
                <Icon aria-hidden="true" />
                <NavRowLabel className="flex-1">{item.label}</NavRowLabel>
                <CountMark count={item.count} label={`${item.count} unread`} />
              </NavRow>
            ))}
          </RowGroupSection>
        </div>
      ) : (
        <EmptyState title="You’re caught up" icon={Bell} line="No unread conversations here." />
      )}
    </FramedPage>
  );
}
