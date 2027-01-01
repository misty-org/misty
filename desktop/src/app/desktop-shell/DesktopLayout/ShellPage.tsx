import { MobileSettingsRedirect } from "@features/account/shell/MobilePairingPage";
import { lazy, Suspense, type ReactNode } from "react";
import { Navigate } from "react-router-dom";
import { EmptyState, Surface } from "@misty-ui/desktop";
import { useWorkspaceViewShown, type DesktopPage, type WorkspaceView } from "@app/windows";
import { useWindowSpace } from "@features/spaces";
import { useWorkspaceViewTitleSafe } from "@shared/lib/workspaceTitlePort";
import { browserAvailable } from "@shared/platform/os";
import { buildThreadRouteId, useBuildThread } from "@features/build/buildThreads";
import { BuildLanding } from "@features/build/BuildLanding";
import { sharedBuildChatRouteId } from "@features/build/shared/sharedBuildChatStore";
import { sharedRouteOf } from "@features/build/shared/sharedRoute";
import { globalPagePath, globalScopeKey, useNavigationOwner } from "@app/shell/shellModes";

const HubPage = lazy(() => import("@features/hub/HubPage").then((m) => ({ default: m.HubPage })));
const TasksTab = lazy(() => import("./panes/TasksTab").then((m) => ({ default: m.TasksTab })));
const EverySpaceCalendar = lazy(() =>
  import("./panes/EverySpaceCalendar").then((m) => ({ default: m.EverySpaceCalendar })),
);
const BotsPage = lazy(() =>
  import("@features/bots/BotsPage").then((m) => ({ default: m.BotsPage })),
);
const WorkflowsPage = lazy(() =>
  import("@features/automations/WorkflowsPage").then((m) => ({ default: m.WorkflowsPage })),
);
const BuildThreadHome = lazy(() =>
  import("@features/build/BuildThreadView").then((m) => ({ default: m.BuildThreadHome })),
);
const SharedWorkspaceHome = lazy(() =>
  import("@features/build/shared/SharedWorkspaceHome").then((m) => ({
    default: m.SharedWorkspaceHome,
  })),
);
const SharedBuildChatView = lazy(() =>
  import("@features/build/shared/SharedBuildChatView").then((m) => ({
    default: m.SharedBuildChatView,
  })),
);
const BrowserPage = lazy(() =>
  import("@features/agents/agent-browser/BrowserWithAgents").then((m) => ({
    default: m.BrowserPageWithAgents,
  })),
);
const FilesPage = lazy(() =>
  import("@features/files").then((files) => ({ default: files.FilesPage })),
);
const PageAgents = lazy(() =>
  import("@features/agents/page-agents/PageAgents").then((m) => ({ default: m.PageAgents })),
);

export function ShellPage({ tab, page }: { tab: WorkspaceView; page: DesktopPage }) {
  const { account, profile, windowId } = useNavigationOwner();
  const space = useWindowSpace();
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
          ) : (
            <WhileShown>
              <Navigate to={globalPagePath("workbench")} replace />
            </WhileShown>
          )
        ) : page === "files" ? (
          <PageAgents page="files" scope={scope} spaceId={space?.id}>
            <FilesPage />
          </PageAgents>
        ) : page === "calendar" ? (
          <EverySpaceCalendar />
        ) : page === "mobile" ? (
          <WhileShown>
            <MobileSettingsRedirect />
          </WhileShown>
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

/** For a page that only leads to another one, which a tab kept behind must not do. */
function WhileShown({ children }: { children: ReactNode }) {
  return useWorkspaceViewShown() ? children : null;
}
