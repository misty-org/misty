import { FolderOpen, FolderPlus, GitBranchPlus, Columns3 } from "lucide-react";
import { MobileSettingsRedirect } from "./MobilePairingPage";
import { remoteBotRouteId } from "./workbench/bot_registry";
import { parseBotWorkspaceId, useBotsStore } from "@/features/sessions";
import { lazy, Suspense } from "react";
import { useNavigate } from "react-router-dom";
import { EmptyState, Surface, WorkbenchLanding } from "@misty/ui";
import {
  useSpaceWindowStore,
  useWorkspaceViewShown,
  type DesktopPage,
  type WorkspaceView,
} from "@/features/app-windows";
import {
  WorkbenchRequest,
  spaceCan,
  spaceTasksPath,
  useWindowSpace,
  type Space,
} from "@/features/spaces";
import { useShortcutLabel } from "@/features/shortcuts";
import { useWorkspaceViewTitleSafe } from "@/shared/lib/workspace_title_port";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  taskWorkspaceActions,
  repositoryWorkspaceActions,
} from "./workbench/workspaces/task_workspace";
import {
  requestWorkspace,
  workspaceRouteId,
  useWorkspaceCatalog,
} from "./workbench/workspaces/catalog";
import { globalPagePath, globalScopeKey, navigationKey, useNavigationOwner } from "./shell_modes";

const HubPage = lazy(() => import("./HubPage").then((m) => ({ default: m.HubPage })));
const ShellTasksHost = lazy(() =>
  import("./ShellTasksHost").then((m) => ({ default: m.ShellTasksHost })),
);
const BotThreadView = lazy(() =>
  import("./workbench/workspaces/BotThreadView").then((m) => ({ default: m.BotThreadView })),
);
const WorkspaceHome = lazy(() =>
  import("./workbench/workspaces/WorkspaceHome").then((m) => ({ default: m.WorkspaceHome })),
);
const EditorPage = lazy(() =>
  import("./workbench/editor/EditorPage").then((m) => ({ default: m.EditorPage })),
);
const BrowserPage = lazy(() =>
  import("@/features/browser/place").then((place) => ({ default: place.BrowserPage })),
);
const FilesPage = lazy(() =>
  import("@/features/file-manager").then((files) => ({ default: files.FilesPage })),
);
const CalendarPage = lazy(() =>
  import("@/features/calendar").then((calendar) => ({ default: calendar.CalendarPage })),
);
const MemoryPage = lazy(() =>
  import("@/features/memory").then((memory) => ({ default: memory.MemoryPage })),
);

export function ShellPage({ tab, page }: { tab: WorkspaceView; page: DesktopPage }) {
  const { account, profile, windowId } = useNavigationOwner();
  const id = useSpaceWindowStore((state) => state.identity.spaceId);
  const space = useWindowSpace();
  const shown = useWorkspaceViewShown();
  const globalPages = new Set<DesktopPage>([
    "workbench",
    "editor",
    "agent-tasks",
    "calendar",
    "memory",
    "skills",
    "hub",
    "browser",
    "files",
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
    (page === "workbench" || page === "editor") && hasTauriInternals()
      ? workspaceRouteId(tab.route)
      : undefined;
  const botId =
    page === "workbench"
      ? (remoteBotRouteId(tab.route) ?? parseBotWorkspaceId(rawWorkspaceParam) ?? undefined)
      : undefined;
  const unifiedBot = useBotsStore((s) => (botId ? s.botsById[botId] : undefined));
  const taskWorkspaces = page === "agent-tasks" && hasTauriInternals();
  const catalog = useWorkspaceCatalog(
    (workspaceId || page === "editor" || taskWorkspaces) && account ? scope : undefined,
  );
  const local = catalog.items.find((item) => item.id === workspaceId);
  const requestId =
    page === "workbench" ? new URLSearchParams(tab.route.split("?")[1]).get("request") : null;
  const requestSpaceId =
    (page === "workbench" ? new URLSearchParams(tab.route.split("?")[1]).get("space") : null) || id;
  useWorkspaceViewTitleSafe(
    tab.id,
    {
      workbench: requestId
        ? "Private request"
        : botId
          ? (unifiedBot?.name ?? "Bot")
          : (local?.name ?? "Work"),
      editor: local?.name ?? "Editor",
      skills: "Skills",
      "agent-tasks": "Tasks",
      calendar: "Calendar",
      memory: "Memory",
      hub: "Hub",
      browser: "Browser",
      files: "Files",
      mobile: "Mobile",
    }[page],
  );
  if (!shown && !keptPages.has(page)) return null;
  const tabPath = tab.route.split(/[?#]/)[0];
  // Work also answers for the pages it replaced, so a saved tab from before still opens.
  const validPath =
    tabPath === globalPagePath(page) ||
    (page === "workbench" && /\/(?:workbench|terminal|activity|browser)$/.test(tabPath ?? ""));
  if (!account || (id && !space && tabPath !== globalPagePath(page)) || !validPath) {
    return <EmptyState title="This page isn’t available in this Space" />;
  }
  return (
    <Surface tone="page" className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      <Suspense fallback={null}>
        {page === "browser" ? (
          <BrowserPage />
        ) : page === "files" ? (
          <FilesPage />
        ) : page === "calendar" ? (
          <CalendarPage />
        ) : page === "memory" ? (
          <MemoryPage />
        ) : page === "editor" ? (
          <EditorPage key={scope} id={workspaceId} scope={scope} space={space} tabId={tab.id} />
        ) : page === "mobile" ? (
          <MobileSettingsRedirect />
        ) : page === "hub" || page === "skills" ? (
          <HubPage
            key={scope}
            scope={scope}
            route={page === "skills" ? "?tab=skills" : tab.route}
          />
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
        ) : requestId && requestSpaceId ? (
          <WorkbenchRequest id={requestId} spaceId={requestSpaceId} />
        ) : botId ? (
          <BotThreadView key={`bot:${botId}`} botId={botId} />
        ) : workspaceId ? (
          <WorkspaceHome key={scope} id={workspaceId} scope={scope} space={space} tabId={tab.id} />
        ) : (
          <Workbench key={scope} scope={scope} space={space} />
        )}
      </Suspense>
    </Surface>
  );
}

const keptPages = new Set<DesktopPage>([
  "workbench",
  "editor",
  "calendar",
  "memory",
  "browser",
  "files",
  "agent-tasks",
  "hub",
  "skills",
]);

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
