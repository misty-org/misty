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
import { ShellPage } from "@/desktop/shell/DesktopLayout/ShellPage";

const DirectMessagesPage = lazy(
  () => import("@/desktop/shell/DesktopLayout/navbar/DirectMessagesPage"),
);
const SpaceWorkspaceSurface = lazy(loadSpaceSurface);

export function WorkspaceSurface({ tab }: { tab: WorkspaceView }) {
  const page = desktopPageFromRoute(tab.route);
  if (tab.placeholder) return <EmptyWorkspacePane />;
  const commit = tab.fresh
    ? () => useWorkspaceStore.getState().commitPlaceholder(tab.id)
    : undefined;
  return (
    <RenderErrorBoundary key={`${tab.id}:${tab.surfaceId}`} scope="tab">
      <div className="contents" onInputCapture={commit} onClickCapture={commit}>
        <WorkspaceViewRouteScope tab={tab}>
          <Suspense fallback={null}>
            {page ? (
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
