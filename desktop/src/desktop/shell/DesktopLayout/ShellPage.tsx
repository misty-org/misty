import { MobileSettingsRedirect } from "./MobilePairingPage";
import { oldBotRoute } from "./bots/bot_chats";
import { lazy, Suspense } from "react";
import { Navigate } from "react-router-dom";
import { EmptyState, Surface } from "@misty/ui";
import {
  useSpaceWindowStore,
  useWorkspaceViewShown,
  type DesktopPage,
  type WorkspaceView,
} from "@/features/app-windows";
import { useWindowSpace } from "@/features/spaces";
import { useWorkspaceViewTitleSafe } from "@/shared/lib/workspace_title_port";
import { browserAvailable } from "@/shared/platform/os";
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
import { buildThreadRouteId, useBuildThread } from "./workbench/build_threads";
import { BuildLanding } from "./workbench/BuildLanding";
import { sharedRouteOf } from "./workbench/shared/shared_route";
import { globalPagePath, globalScopeKey, navigationKey, useNavigationOwner } from "./shell_modes";

const HubPage = lazy(() => import("./HubPage").then((m) => ({ default: m.HubPage })));
const UnifiedTasksPage = lazy(() =>
  import("@/features/spaces/space_screens").then((m) => ({ default: m.UnifiedTasksPage })),
);
const EverySpaceCalendar = lazy(() =>
  import("@/features/spaces/space_screens").then((m) => ({ default: m.EverySpaceCalendar })),
);
const BotsPage = lazy(() => import("./bots/BotsPage").then((m) => ({ default: m.BotsPage })));
const WorkflowsPage = lazy(() =>
  import("./workflows/WorkflowsPage").then((m) => ({ default: m.WorkflowsPage })),
);
const WorkspaceHome = lazy(() =>
  import("./workbench/workspaces/WorkspaceHome").then((m) => ({ default: m.WorkspaceHome })),
);
const BuildThreadHome = lazy(() =>
  import("./workbench/BuildThreadView").then((m) => ({ default: m.BuildThreadHome })),
);
const SharedWorkspaceHome = lazy(() =>
  import("./workbench/shared/SharedWorkspaceHome").then((m) => ({
    default: m.SharedWorkspaceHome,
  })),
);
const BrowserPage = lazy(() =>
  import("@/features/browser/place").then((place) => ({ default: place.BrowserPage })),
);
const FilesPage = lazy(() =>
  import("@/features/file-manager").then((files) => ({ default: files.FilesPage })),
);
const PageAgents = lazy(() =>
  import("./page-agents/PageAgents").then((m) => ({ default: m.PageAgents })),
);

export function ShellPage({ tab, page }: { tab: WorkspaceView; page: DesktopPage }) {
  const { account, profile, windowId } = useNavigationOwner();
  const id = useSpaceWindowStore((state) => state.identity.spaceId);
  const space = useWindowSpace();
  const shown = useWorkspaceViewShown();
  const globalPages = new Set<DesktopPage>([
    "workbench",
    "bots",
    "automations",
    "agent-tasks",
    "calendar",
    "skills",
    "hub",
    "browser",
    "files",
    "mobile",
  ]);
  const scope = globalPages.has(page)
    ? globalScopeKey(account, profile, windowId)
    : navigationKey(account, profile, windowId, id);
  const threadId = page === "workbench" ? buildThreadRouteId(tab.route) : undefined;
  const workspaceId =
    page === "workbench" && !threadId && hasTauriInternals()
      ? workspaceRouteId(tab.route)
      : undefined;
  // A tab saved while Bots were still workspaces.
  const movedBot = page === "workbench" ? oldBotRoute(tab.route) : undefined;
  const shared = page === "workbench" ? sharedRouteOf(tab.route) : undefined;
  const taskWorkspaces = page === "agent-tasks" && hasTauriInternals();
  const catalog = useWorkspaceCatalog(
    (workspaceId || taskWorkspaces) && account ? scope : undefined,
  );
  const local = catalog.items.find((item) => item.id === workspaceId);
  const thread = useBuildThread(threadId && account ? scope : undefined, threadId);
  useWorkspaceViewTitleSafe(
    tab.id,
    {
      // A shared workspace and a Bot name their own tab.
      workbench: shared ? "" : (thread?.title ?? local?.name ?? "Build"),
      bots: "",
      automations: "Automations",
      skills: "Skills",
      "agent-tasks": "Tasks",
      calendar: "Calendar",
      hub: "Hub",
      browser: "Browser",
      files: "Files",
      mobile: "Mobile",
    }[page],
  );
  if (!shown && !keptPages.has(page)) return null;
  const tabPath = tab.route.split(/[?#]/)[0];
  // Build also answers for /work and the older pages it replaced so saved tabs still open.
  const validPath =
    tabPath === globalPagePath(page) ||
    (page === "workbench" &&
      (tabPath === "/work" || /\/(?:workbench|terminal|activity|editor|memory)$/.test(tabPath ?? "")));
  if (
    !account ||
    (id && !space && tabPath !== globalPagePath(page) && page !== "workbench") ||
    !validPath
  ) {
    return <EmptyState title="This page isn’t available in this Space" />;
  }
  return (
    <Surface tone="page" className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
      <Suspense fallback={null}>
        {page === "browser" ? (
          browserAvailable() ? (
            <PageAgents page="browser" scope={scope} spaceId={space?.id}>
              <BrowserPage />
            </PageAgents>
          ) : shown ? (
            <Navigate to={globalPagePath("workbench")} replace />
          ) : null
        ) : page === "files" ? (
          <PageAgents page="files" scope={scope} spaceId={space?.id}>
            <FilesPage />
          </PageAgents>
        ) : page === "calendar" ? (
          <EverySpaceCalendar />
        ) : page === "mobile" ? (
          <MobileSettingsRedirect />
        ) : page === "hub" || page === "skills" ? (
          <HubPage
            key={scope}
            scope={scope}
            route={page === "skills" ? "?tab=skills" : tab.route}
          />
        ) : page === "agent-tasks" ? (
          <UnifiedTasksPage
            key={scope}
            space={space}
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
        ) : page === "bots" ? (
          <BotsPage route={tab.route} tabId={tab.id} />
        ) : page === "automations" ? (
          <WorkflowsPage route={tab.route} tabId={tab.id} />
        ) : movedBot ? (
          // Hidden tabs stay mounted, so only the one on screen may move the window.
          shown ? (
            <Navigate to={movedBot} replace />
          ) : null
        ) : shared ? (
          <SharedWorkspaceHome
            key={`${scope}:${shared.workspaceId}`}
            route={shared}
            account={account}
            scope={scope}
            tabId={tab.id}
          />
        ) : threadId ? (
          <BuildThreadHome
            key={`${scope}:${threadId}`}
            scope={scope}
            threadId={threadId}
            account={account}
            space={space}
            tabId={tab.id}
          />
        ) : workspaceId ? (
          <WorkspaceHome key={scope} id={workspaceId} scope={scope} space={space} tabId={tab.id} />
        ) : (
          <BuildLanding key={scope} account={account} scope={scope} />
        )}
      </Suspense>
    </Surface>
  );
}

const keptPages = new Set<DesktopPage>([
  "workbench",
  "bots",
  "automations",
  "calendar",
  "agent-tasks",
  "hub",
  "browser",
  "files",
  "skills",
]);
