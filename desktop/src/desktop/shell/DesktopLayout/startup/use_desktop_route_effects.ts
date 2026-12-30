import { routes } from "@/shell";
import {
  activeLayoutView,
  spaceWindow,
  allLayoutViews,
  useWorkspaceStore,
  workspaceSurfaceFromRoute,
} from "@/features/app-windows";
import { useEffect, type MutableRefObject } from "react";
import type { Location, NavigateFunction } from "react-router-dom";
import { settingsFallbackRoute } from "@/features/account";
import { movedSettingsRoute } from "@/shared/lib/hub_route";
import { enterSpaceOf } from "@/desktop/shell/DesktopLayout/navbar/space_navigation";

export function useDesktopRouteEffects(options: {
  location: Location;
  navigate: NavigateFunction;
  lastAppRoute: string;
  lastNonSettingsRouteRef: MutableRefObject<string>;
  openSettingsOverlay: () => void;
}) {
  const { location, navigate, lastAppRoute, lastNonSettingsRouteRef, openSettingsOverlay } =
    options;
  const openWorkspaceSurface = useWorkspaceStore((state) => state.openSurface);

  useEffect(() => {
    if (!location.pathname.startsWith("/settings")) return;
    const moved = movedSettingsRoute(location.pathname);
    if (moved) {
      navigate(moved, { replace: true });
      return;
    }
    openSettingsOverlay();
    navigate(settingsFallbackRoute(lastNonSettingsRouteRef.current, lastAppRoute), {
      replace: true,
    });
  }, [lastAppRoute, lastNonSettingsRouteRef, location.pathname, navigate, openSettingsOverlay]);

  useEffect(() => {
    const currentRoute = `${location.pathname}${location.search}${location.hash}`;
    // A workspace renders the dock instead of the route outlet. Handle its
    // index here, after recovery.
    if (location.pathname === routes.root) {
      navigate(activeLayoutView(useWorkspaceStore.getState().layout)?.route ?? routes.newTab, {
        replace: true,
      });
      return;
    }
    if (currentRoute === routes.newTab || currentRoute.endsWith("/new")) {
      const state = useWorkspaceStore.getState();
      const views = allLayoutViews(state.layout);
      const existingPlaceholder = views.find((v) => v.placeholder);
      if (existingPlaceholder) {
        state.focusView(existingPlaceholder.id);
      }
      return;
    }
    const active = activeLayoutView(useWorkspaceStore.getState().layout);
    if (currentRoute === routes.spaces && !spaceWindow().spaceId) {
      navigate(
        active?.surfaceId === "work" || active?.surfaceId === "chats" ? active.route : routes.build,
        { replace: true },
      );
      return;
    }
    enterSpaceOf(currentRoute);
    const surface = workspaceSurfaceFromRoute(currentRoute);
    if (surface) {
      // Without a Space, an empty tab opens Build at once.
      if (
        surface.route === currentRoute &&
        active?.route === currentRoute &&
        (!active.placeholder || spaceWindow().spaceId)
      )
        return;
      const view = openWorkspaceSurface(surface);
      if (view.route !== currentRoute) navigate(view.route, { replace: true });
    }
  }, [location.pathname, location.search, location.hash, navigate, openWorkspaceSurface]);
}
