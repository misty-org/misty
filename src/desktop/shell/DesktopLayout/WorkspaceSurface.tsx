import { agentDraftRoute } from "@/shared/lib/agent_draft_route";
import { lazy, Suspense } from "react";
import {
  desktopPageFromRoute,
  WorkspaceViewRouteScope,
  useWorkspaceStore,
  type WorkspaceView,
} from "@/features/app-windows";
import { RenderErrorBoundary } from "@/desktop/shell/RenderErrorBoundary";
import { QuietPane } from "@misty/ui";
import { NoSpaces, useSpacesStore } from "@/features/spaces";
import { loadSpaceSurface } from "./workspace_surface_loaders";
import { ShellPage } from "./ShellPage";

const AgentDraftPage = lazy(() => import("./AgentDraftPage"));
const DirectMessagesPage = lazy(() => import("./DirectMessagesPage"));
const SpaceWorkspaceSurface = lazy(loadSpaceSurface);

export function WorkspaceSurface({ tab }: { tab: WorkspaceView }) {
  const draft = agentDraftRoute(tab.route);
  const page = desktopPageFromRoute(tab.route);
  if (tab.placeholder) return <EmptyWorkspacePane />;
  return (
    <RenderErrorBoundary key={`${tab.id}:${tab.surfaceId}`} scope="tab">
      <div
        className="contents"
        onInputCapture={() => useWorkspaceStore.getState().commitPlaceholder(tab.id)}
        onClickCapture={() => useWorkspaceStore.getState().commitPlaceholder(tab.id)}
      >
        <WorkspaceViewRouteScope tab={tab}>
          <Suspense fallback={null}>
            {draft ? (
              <AgentDraftPage key={tab.route} id={draft.id} />
            ) : page ? (
              <ShellPage tab={tab} page={page} />
            ) : tab.surfaceId === "chats" ? (
              <DirectMessagesPage tab={tab} />
            ) : tab.surfaceId === "space" ? (
              <SpaceWorkspaceSurface tab={tab} />
            ) : (
              <EmptyWorkspacePane />
            )}
          </Suspense>
        </WorkspaceViewRouteScope>
      </div>
    </RenderErrorBoundary>
  );
}

export function EmptyWorkspacePane() {
  const noSpace = useSpacesStore((state) => state.snapshotReady && !state.spaces.length);
  return noSpace ? <NoSpaces /> : <QuietPane className="h-full" />;
}
