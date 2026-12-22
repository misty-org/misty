import {
  FolderOpen,
  FolderPlus,
  GitBranchPlus,
  Columns3,
  PanelRight,
} from "lucide-react";
import { MobileSettingsRedirect } from "./MobilePairingPage";
import { HubPage } from "./HubPage";
import { ShellTasksHost, SpaceAutomations, SpaceThreadsPage } from "./ShellTasksHost";
import { BotThreadView } from "./workbench/workspaces/BotThreadView";
import { remoteBotRouteId } from "./workbench/bot_registry";
import { parseBotWorkspaceId, useBotsStore } from "@/features/sessions";
import { lazy, Suspense, useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { EmptyState, Surface, WorkbenchLanding } from "@misty/ui";
import { WorkbenchBotRooms } from "@/features/agents";
import { pluginScope } from "@/features/plugins";
import {
  useSpaceWindowStore,
  useWorkspaceViewShown,
  type DesktopPage,
  type WorkspaceView,
} from "@/features/app-windows";
import {
  WorkbenchHandoff,
  spaceCan,
  spaceTasksPath,
  useSpacesStore,
  useWindowSpace,
  type Space,
} from "@/features/spaces";
import { useShortcutLabel } from "@/features/shortcuts";
import { useWorkspaceViewTitleSafe } from "@/shared/lib/workspace_title_port";
import { hasTauriInternals } from "@/shared/platform/tauri";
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

const BrowserPage = lazy(() =>
  import("@/features/browser/place").then((place) => ({ default: place.BrowserPage })),
);

export function ShellPage({ tab, page }: { tab: WorkspaceView; page: DesktopPage }) {
  const { account, profile, windowId } = useNavigationOwner();
  const id = useSpaceWindowStore((state) => state.identity.spaceId);
  const space = useWindowSpace();
  const personalSpace = useSpacesStore(
    (s) => s.spaces.find((item) => item.is_personal) ?? s.spaces[0],
  );
  const automationSpace = space ?? personalSpace;
  const shown = useWorkspaceViewShown();
  const navigate = useNavigate();
  const [roomBusy, setRoomBusy] = useState(false);
  const botRoom =
    page === "workbench" && hasTauriInternals()
      ? new URLSearchParams(tab.route.split("?")[1]).get("botRoom")
      : null;
  const [editingAutomation, setEditingAutomation] = useState(false);
  const globalPages = new Set<DesktopPage>([
    "workbench",
    "agent-tasks",
    "plugins",
    "skills",
    "automations",
    "hub",
    "browser",
    "mobile",
  ]);
  const scope = globalPages.has(page)
    ? globalScopeKey(account, profile, windowId)
    : navigationKey(account, profile, windowId, id);
  const rawWorkspaceParam =
    page === "workbench"
      ? new URLSearchParams(tab.route.split("?")[1]?.split("#")[0] ?? "").get("workspace")
      : null;
  const workspaceId =
    page === "workbench" && hasTauriInternals() ? workspaceRouteId(tab.route) : undefined;
  const botId =
    page === "workbench"
      ? (remoteBotRouteId(tab.route) ?? parseBotWorkspaceId(rawWorkspaceParam) ?? undefined)
      : undefined;
  const unifiedBot = useBotsStore((s) => (botId ? s.botsById[botId] : undefined));
  const taskWorkspaces = page === "agent-tasks" && hasTauriInternals();
  const catalog = useWorkspaceCatalog(
    (workspaceId || taskWorkspaces) && account ? scope : undefined,
  );
  const local = catalog.items.find((item) => item.id === workspaceId);
  const handoff =
    page === "workbench" ? new URLSearchParams(tab.route.split("?")[1]).get("handoff") : null;
  const handoffSpaceId =
    (page === "workbench" ? new URLSearchParams(tab.route.split("?")[1]).get("space") : null) || id;
  useEffect(() => {
    if (!account || !shown) return;
    const onOpenPanel = (event: Event) => {
      const panelKey = (event as CustomEvent<{ panelKey?: string }>).detail?.panelKey;
      if (panelKey) navigate(globalPagePath("hub") + "?panel=" + encodeURIComponent(panelKey));
    };
    window.addEventListener("misty:open-plugin-panel", onOpenPanel);
    return () => window.removeEventListener("misty:open-plugin-panel", onOpenPanel);
  }, [account, shown, id, navigate]);
  useWorkspaceViewTitleSafe(
    tab.id,
    {
      workbench: botRoom
        ? "Bot groups"
        : handoff
          ? "Private request"
          : botId
            ? (unifiedBot?.name ?? "Bot")
            : (local?.name ?? "Work"),
      plugins: "Plugins",
      skills: "Skills",
      automations: "Automations",
      "agent-tasks": "Tasks",
      "agent-threads": "Agent threads",
      hub: "Hub",
      browser: "Browser",
      mobile: "Mobile",
    }[page],
  );
  if (!shown && !keptPages.has(page) && !(botRoom && roomBusy) && !editingAutomation) return null;
  const tabPath = tab.route.split(/[?#]/)[0];
  // Work also answers for the pages it replaced, so a saved tab from before still opens.
  const validPath =
    tabPath === localPagePath(id, page) ||
    tabPath === globalPagePath(page) ||
    (page === "workbench" && /\/(?:workbench|terminal|activity)$/.test(tabPath ?? ""));
  if (
    !account ||
    ((page === "agent-threads" || botRoom) && (!id || space?.id !== id)) ||
    (!automationSpace && page === "automations") ||
    (id && !space && tabPath !== globalPagePath(page)) ||
    !validPath
  ) {
    return <EmptyState title="This page isn’t available in this Space" />;
  }
  return (
    <Surface tone="page" className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      {page === "browser" ? (
        <Suspense fallback={null}>
          <BrowserPage />
        </Suspense>
      ) : page === "mobile" ? (
        <MobileSettingsRedirect />
      ) : page === "hub" || page === "plugins" || page === "skills" ? (
        <HubPage
          key={scope}
          scope={scope}
          pluginScopeId={pluginScope(account, profile, null)}
          route={tab.route}
          initialTab={page === "skills" ? "skills" : page === "plugins" ? "installed" : undefined}
        />
      ) : page === "automations" && automationSpace ? (
        <SpaceAutomations
          key={scope}
          spaceId={automationSpace.id}
          route={tab.route}
          onEditingChange={setEditingAutomation}
        />
      ) : page === "agent-threads" && id && space?.id === id ? (
        <SpaceThreadsPage key={scope} spaceId={id} route={tab.route} />
      ) : page === "agent-tasks" ? (
        <ShellTasksHost
          key={scope}
          scope={scope}
          catalog={catalog}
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
      ) : handoff && handoffSpaceId ? (
        <WorkbenchHandoff id={handoff} spaceId={handoffSpaceId} />
      ) : botId ? (
        <BotThreadView key={`bot:${botId}`} botId={botId} />
      ) : workspaceId ? (
        <WorkspaceHome
          key={scope}
          id={workspaceId}
          scope={scope}
          space={space}
          tabId={tab.id}
          automationSpaceId={automationSpace?.id}
          onEditingChange={setEditingAutomation}
        />
      ) : (
        <Workbench key={scope} scope={scope} space={space} />
      )}
    </Surface>
  );
}

const keptPages = new Set<DesktopPage>(["workbench", "browser", "agent-tasks", "hub", "plugins", "skills"]);

function Workbench({ space, scope }: { space?: Space; scope: string }) {
  const navigate = useNavigate();
  const desktop = hasTauriInternals();
  const createLabel = useShortcutLabel("workspace.new_local");
  const previousLabel = useShortcutLabel("workspace.previous_local");
  const nextLabel = useShortcutLabel("workspace.next_local");
  const spaceLabel = useShortcutLabel("app.switch_space");
  const modeLabel = useShortcutLabel("app.previous_mode");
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
        space ? [openTasks, ...(desktop ? workspaces : [])] : desktop ? workspaces : undefined
      }
      shortcuts={
        desktop
          ? [
              { label: "Create workspace", keys: createLabel },
              { label: "Move up workspace", keys: previousLabel },
              { label: "Move down workspace", keys: nextLabel },
            ]
          : [
              { label: "Switch Space", keys: spaceLabel },
              { label: "Previous page", keys: modeLabel },
            ]
      }
    />
  );
}
