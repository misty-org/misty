import { useCallback, useEffect } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { useShortcutHandler } from "@/features/shortcuts";
import {
  canCloseWorkspaceView,
  dockLeaves,
  findDockLeaf,
  useWorkspaceStore,
  type WorkspaceView,
} from "@/features/app-windows";
import { openWorkspaceRoute } from "./space_navigation";

/**
 * Pages have no tabs, so closing one only ever closes a pane opened beside another. The Browser
 * answers the tab shortcuts for its own pages.
 */
export function useWorkspaceTabShortcuts(navigateToActiveLayoutTab: () => void) {
  const location = useLocation();
  const navigate = useNavigate();
  const closePane = useCallback(() => {
    const state = useWorkspaceStore.getState();
    if (dockLeaves(state.layout.root).length < 2) return;
    const view = findDockLeaf(state.layout.root, state.layout.focusedPaneId)?.views[0];
    if (view && state.closeView(view.id)) navigateToActiveLayoutTab();
  }, [navigateToActiveLayoutTab]);
  const canClosePane = useCallback(() => {
    const { layout } = useWorkspaceStore.getState();
    return (
      dockLeaves(layout.root).length > 1 &&
      canCloseWorkspaceView(findDockLeaf(layout.root, layout.focusedPaneId)?.views[0])
    );
  }, []);
  const open = useCallback(
    (view: WorkspaceView) => {
      if (`${location.pathname}${location.search}` !== view.route)
        navigate(view.route, { replace: true });
    },
    [location.pathname, location.search, navigate],
  );
  useShortcutHandler("workspace.close_tab", closePane, canClosePane);
  useShortcutHandler(
    "app.open_chat",
    useCallback(() => openWorkspaceRoute("/chats", open), [open]),
  );

  useEffect(() => {
    const focusRequestedView = (event: Event) => {
      const id = (event as CustomEvent<{ tabId?: string }>).detail?.tabId;
      if (!id || !useWorkspaceStore.getState().focusView(id)) return;
      const view = dockLeaves(useWorkspaceStore.getState().layout.root)
        .flatMap((pane) => pane.views)
        .find((candidate) => candidate.id === id);
      if (view) open(view);
    };
    window.addEventListener("misty:focus-workspace-tab", focusRequestedView);
    return () => window.removeEventListener("misty:focus-workspace-tab", focusRequestedView);
  }, [open]);
}
