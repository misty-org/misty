import { lazy, Suspense } from "react";
import {
  WorkspaceViewRouteScope,
  useWorkspaceStore,
  type WorkspaceView,
} from "@/features/app-windows";
import { RenderErrorBoundary } from "@/app/layouts/RenderErrorBoundary";
import { QuietPane } from "@misty/ui";
import {
  loadAgentsSurface,
  loadDirectSurface,
  loadSpaceSurface,
  loadWebSurface,
} from "./workspace_surface_loaders";

const SpaceWorkspaceSurface = lazy(loadSpaceSurface);
const AgentsPage = lazy(loadAgentsSurface);
const DirectSurface = lazy(loadDirectSurface);
const WebTabSurface = lazy(loadWebSurface);

export function WorkspaceSurface({ tab }: { tab: WorkspaceView }) {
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
            {tab.surfaceId === "space" ? (
              <SpaceWorkspaceSurface tab={tab} />
            ) : tab.surfaceId === "agents" ? (
              <AgentsPage />
            ) : tab.surfaceId === "direct" ? (
              <DirectSurface tab={tab} />
            ) : tab.surfaceId === "browser" ? (
              <WebTabSurface tab={tab} />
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
  return <QuietPane className="h-full" />;
}
