import { routes, startsWithLocalDraft } from "@/shell";
import { agentDraftsPath } from "@/shared/lib/agent_draft_route";
import {
  activeLayoutView,
  spaceWindow,
  allLayoutViews,
  isRetiredWebRoute,
  useWorkspaceStore,
  workspaceSurfaceFromRoute,
} from "@/features/app-windows";
import { useEffect, type MutableRefObject } from "react";
import type { Location, NavigateFunction } from "react-router-dom";
import { settingsFallbackRoute } from "@/features/account";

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
    openSettingsOverlay();
    navigate(settingsFallbackRoute(lastNonSettingsRouteRef.current, lastAppRoute), {
      replace: true,
    });
  }, [lastAppRoute, lastNonSettingsRouteRef, location.pathname, navigate, openSettingsOverlay]);

  useEffect(() => {
    const currentRoute = `${location.pathname}${location.search}${location.hash}`;
    // A workspace renders the dock instead of the route outlet. Handle its
    // index here, after recovery and before the retired-page redirect.
    // Adapted from T3 Code _chat.index (3230a8a3, MIT © 2026 T3 Tools Inc.).
    if (location.pathname === routes.root) {
      const state = useWorkspaceStore.getState();
      const space = spaceWindow().spaceId;
      const startDraft =
        space && state.side === space && startsWithLocalDraft()
          ? workspaceSurfaceFromRoute(agentDraftsPath)
          : null;
      if (startDraft) {
        const draft = allLayoutViews(state.layout).find(
          (view) => !view.placeholder && view.route === agentDraftsPath,
        );
        if (draft) state.focusView(draft.id);
        else state.addSurface(startDraft);
        navigate(agentDraftsPath, { replace: true });
      } else {
        navigate(activeLayoutView(state.layout)?.route ?? routes.newTab, { replace: true });
      }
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
    if (isRetiredWebRoute(currentRoute)) {
      navigate("/work", { replace: true });
      return;
    }
    if (
      (currentRoute === routes.agents || currentRoute === routes.spaces) &&
      !spaceWindow().spaceId
    ) {
      const active = activeLayoutView(useWorkspaceStore.getState().layout);
      navigate(
        active?.surfaceId === "work" || active?.surfaceId === "chats" ? active.route : "/work",
        { replace: true },
      );
      return;
    }
    const surface = workspaceSurfaceFromRoute(currentRoute);
    if (surface) {
      if (
        surface.route === currentRoute &&
        activeLayoutView(useWorkspaceStore.getState().layout)?.route === currentRoute
      )
        return;
      const view = openWorkspaceSurface(surface);
      if (view.route !== currentRoute) navigate(view.route, { replace: true });
    }
  }, [location.pathname, location.search, location.hash, navigate, openWorkspaceSurface]);
}
