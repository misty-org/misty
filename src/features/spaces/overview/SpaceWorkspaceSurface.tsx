import { useEffect } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { useAuth } from "@/features/account";
import { useWorkspaceViewFocused } from "@/features/app-windows";
import type { WorkspaceView } from "@/features/app-windows/core";
import { EmptyState, ErrorState, PaneLoading, Surface } from "@misty/ui";
import { NoSpaces } from "@/features/spaces/create/NoSpaces";
import { SpaceSectionView } from "./SpaceSectionView";
import { windowSpace } from "@/features/app-windows";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { defaultSpaceRoute } from "@/features/spaces/routes/default_space_route";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { renamedSectionPath, useSpaceRoute } from "@/features/spaces/routes/space_route";
import { SpacePageShortcuts } from "@/features/spaces/components/SpacePageShortcuts";
export function SpaceWorkspaceSurface({ tab }: { tab: WorkspaceView }) {
  const { user } = useAuth();
  const navigate = useNavigate();
  const location = useLocation();
  const setViewingSpace = useSpacesStore((state) => state.setViewingSpace);
  const route = useSpaceRoute();
  const spaces = useSpacesStore((state) => state.spaces);
  const ready = useSpacesStore((state) => state.snapshotReady);
  const error = useSpacesStore((state) => state.error);
  const load = useSpacesStore((state) => state.load);
  const space = spaces.find((item) => item.id === route.activeSpaceId);
  const fallback = hasTauriInternals() ? windowSpace(spaces) : spaces[0];
  useEffect(() => {
    if (!route.activeSpaceId && ready && fallback) {
      navigate(defaultSpaceRoute(fallback.id), { replace: true });
    }
  }, [fallback, ready, route.activeSpaceId, navigate]);
  useEffect(() => {
    if (!route.activeSpaceId) return;
    const base = `/spaces/${encodeURIComponent(route.activeSpaceId)}`;
    if (location.pathname === base) {
      navigate(`${defaultSpaceRoute(route.activeSpaceId)}${location.search}${location.hash}`, {
        replace: true,
      });
    }
    const renamed = renamedSectionPath(location.pathname);
    if (renamed) navigate(`${renamed}${location.search}${location.hash}`, { replace: true });
  }, [location.hash, location.pathname, location.search, navigate, route.activeSpaceId]);

  if (!user) return null;

  if (!ready)
    return (
      <Surface tone="page" className="flex h-full min-h-0 flex-col overflow-hidden">
        {error ? (
          <ErrorState
            title="Spaces could not be loaded"
            action={{ label: "Try again", onClick: () => void load({ force: true }) }}
          />
        ) : (
          <PaneLoading label="Loading Space" />
        )}
      </Surface>
    );

  if (!route.activeSpaceId) return fallback ? null : <NoSpaces />;

  if (!space) return <EmptyState title="This Space is unavailable" />;
  return (
    <>
      <ViewingSpace spaceId={space.id} onView={setViewingSpace} />
      <section
        className="relative flex h-full min-h-0 min-w-0 overflow-hidden"
        data-space-workspace={route.activeSpaceId}
        aria-label={`${space?.name ?? "Space"} workspace`}
      >
        <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
          <SpacePageShortcuts space={space} />
          <div className="min-h-0 flex-1 overflow-hidden">
            <SpaceSectionView
              spaceId={route.activeSpaceId}
              section={route.section}
              itemId={route.itemId}
              workspaceTabId={tab.id}
            />
          </div>
        </div>
      </section>
    </>
  );
}

function ViewingSpace(props: { spaceId: string; onView(spaceId: string): void }) {
  const focused = useWorkspaceViewFocused();
  const { spaceId, onView } = props;
  useEffect(() => {
    if (!focused) return;
    onView(spaceId);
    return () => onView("");
  }, [focused, spaceId, onView]);
  return null;
}
