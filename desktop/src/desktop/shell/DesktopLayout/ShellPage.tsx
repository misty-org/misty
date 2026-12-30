import { MobileSettingsRedirect } from "./account/MobilePairingPage";
import { lazy, Suspense } from "react";
import { Navigate } from "react-router-dom";
import { EmptyState, Surface } from "@misty/ui";
import {
  useWorkspaceViewShown,
  type DesktopPage,
  type WorkspaceView,
} from "@/features/app-windows";
import { useWindowSpace } from "@/features/spaces";
import { useWorkspaceViewTitleSafe } from "@/shared/lib/workspace_title_port";
import { browserAvailable } from "@/shared/platform/os";
import { buildThreadRouteId, useBuildThread } from "./build-page/build_threads";
import { BuildLanding } from "./build-page/BuildLanding";
import { sharedBuildChatRouteId } from "./build-page/shared/shared_build_chat_store";
import { sharedRouteOf } from "./build-page/shared/shared_route";
import { globalPagePath, globalScopeKey, useNavigationOwner } from "./navbar/shell_modes";

const HubPage = lazy(() => import("./hub/HubPage").then((m) => ({ default: m.HubPage })));
const TasksTab = lazy(() => import("./panes/TasksTab").then((m) => ({ default: m.TasksTab })));
const EverySpaceCalendar = lazy(() =>
  import("./panes/EverySpaceCalendar").then((m) => ({ default: m.EverySpaceCalendar })),
);
const BotsPage = lazy(() => import("./bots/BotsPage").then((m) => ({ default: m.BotsPage })));
const OfficePage = lazy(() =>
  import("./office/OfficePage").then((m) => ({ default: m.OfficePage })),
);
const WorkflowsPage = lazy(() =>
  import("./workflows/WorkflowsPage").then((m) => ({ default: m.WorkflowsPage })),
);
const BuildThreadHome = lazy(() =>
  import("./build-page/BuildThreadView").then((m) => ({ default: m.BuildThreadHome })),
);
const SharedWorkspaceHome = lazy(() =>
  import("./build-page/shared/SharedWorkspaceHome").then((m) => ({
    default: m.SharedWorkspaceHome,
  })),
);
const SharedBuildChatView = lazy(() =>
  import("./build-page/shared/SharedBuildChatView").then((m) => ({
    default: m.SharedBuildChatView,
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
  const space = useWindowSpace();
  const shown = useWorkspaceViewShown();
  const scope = globalScopeKey(account, profile, windowId);
  const threadId = page === "workbench" ? buildThreadRouteId(tab.route) : undefined;
  const sharedBuildChatId = page === "workbench" ? sharedBuildChatRouteId(tab.route) : undefined;
  const shared = page === "workbench" ? sharedRouteOf(tab.route) : undefined;
  const thread = useBuildThread(threadId && account ? scope : undefined, threadId);
  useWorkspaceViewTitleSafe(
    tab.id,
    {
      // A shared workspace, a shared Build chat, a Bot, Tasks and Calendar name their own tab.
      workbench: shared || sharedBuildChatId ? "" : (thread?.title ?? "Build"),
      bots: "",
      office: "Office",
      automations: "Automations",
      skills: "Skills",
      "agent-tasks": "",
      calendar: "",
      hub: "Hub",
      browser: "Browser",
      files: "Files",
      mobile: "Mobile",
    }[page],
  );
  if (!shown && !keptPages.has(page)) return null;
  if (!account) {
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
          <TasksTab key={scope} account={account} scope={scope} space={space} />
        ) : page === "bots" ? (
          <BotsPage route={tab.route} tabId={tab.id} />
        ) : page === "office" ? (
          <OfficePage key={scope} account={account} scope={scope} />
        ) : page === "automations" ? (
          <WorkflowsPage route={tab.route} tabId={tab.id} />
        ) : shared ? (
          <SharedWorkspaceHome
            key={`${scope}:${shared.workspaceId}`}
            route={shared}
            account={account}
            scope={scope}
            tabId={tab.id}
          />
        ) : sharedBuildChatId ? (
          <SharedBuildChatView
            key={`${scope}:${sharedBuildChatId}`}
            sessionId={sharedBuildChatId}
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
