import { agentDraftRoute } from "@/shared/lib/agent_draft_route";
import { lazy, Suspense } from "react";
import {
  desktopPageFromRoute,
  WorkspaceViewRouteScope,
  switchSpaceWindow,
  useWorkspaceStore,
  type WorkspaceView,
} from "@/features/app-windows";
import { RenderErrorBoundary } from "@/desktop/shell/RenderErrorBoundary";
import { EmptyState, QuietPane } from "@misty/ui";
import { NoSpaces, useSpacesStore } from "@/features/spaces";
import { personalChannelRoute } from "./use_space_landing";
import { loadSpaceSurface } from "./workspace_surface_loaders";
import { ShellPage } from "./ShellPage";

const AgentDraftPage = lazy(() => import("./AgentDraftPage"));
const PersonalHome = lazy(() => import("./PersonalHome"));
const SpaceWorkspaceSurface = lazy(loadSpaceSurface);

export function WorkspaceSurface({ tab }: { tab: WorkspaceView }) {
  const personalId = useSpacesStore((state) => state.spaces.find((space) => space.is_personal)?.id);
  const draft = agentDraftRoute(tab.route);
  const page = desktopPageFromRoute(tab.route);
  if (tab.placeholder) return <EmptyWorkspacePane />;
  if (personalId && personalChannelRoute(personalId, tab.route)) {
    return (
      <EmptyState
        title="Personal Home"
        action={{ label: "Open Home", onClick: () => switchSpaceWindow(personalId) }}
      />
    );
  }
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
            ) : tab.surfaceId === "home" ? (
              <PersonalHome tab={tab} />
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
