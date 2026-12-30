import { useCallback } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { useShortcutHandler } from "@/features/shortcuts";
import {
  canCloseWorkspaceView,
  dockLeaves,
  findDockLeaf,
  useWorkspaceStore,
  type WorkspaceView,
} from "@/features/app-windows";
import { openWorkspaceRoute } from "@/desktop/shell/DesktopLayout/navbar/space_navigation";

const focusedPane = () => {
  const { layout } = useWorkspaceStore.getState();
  const pane = findDockLeaf(layout.root, layout.focusedPaneId);
  const view = pane?.views.find((item) => item.id === pane.activeViewId) ?? pane?.views[0];
  return { pane, view, split: dockLeaves(layout.root).length > 1 };
};

const hasSeveralTabs = () => (focusedPane().pane?.views.length ?? 0) > 1;

/**
 * The tab shortcuts for the focused pane. The only tab of the only pane stays open. Browser and
 * Files answer the same shortcuts for their own tabs.
 */
export function useWorkspaceTabShortcuts(navigateToActiveLayoutTab: () => void) {
  const location = useLocation();
  const navigate = useNavigate();
  const closeTab = useCallback(() => {
    const { pane, view } = focusedPane();
    if (pane && view && useWorkspaceStore.getState().closeView(view.id, pane.id))
      navigateToActiveLayoutTab();
  }, [navigateToActiveLayoutTab]);
  const canCloseTab = useCallback(() => {
    const { view, split } = focusedPane();
    return (split || hasSeveralTabs()) && canCloseWorkspaceView(view);
  }, []);
  const open = useCallback(
    (view: WorkspaceView) => {
      if (`${location.pathname}${location.search}` !== view.route)
        navigate(view.route, { replace: true });
    },
    [location.pathname, location.search, navigate],
  );
  const step = (direction: 1 | -1) => () => {
    const { pane, view } = focusedPane();
    if (!pane || !view) return;
    const next = pane.views.at((pane.views.indexOf(view) + direction) % pane.views.length);
    if (!next) return;
    useWorkspaceStore.getState().focusView(next.id);
    open(next);
  };
  useShortcutHandler("workspace.close_tab", closeTab, canCloseTab);
  useShortcutHandler("workspace.next_tab", step(1), hasSeveralTabs);
  useShortcutHandler("workspace.previous_tab", step(-1), hasSeveralTabs);
  useShortcutHandler(
    "workspace.reopen_tab",
    useCallback(() => {
      const restored = useWorkspaceStore.getState().reopenClosedView(0);
      if (restored) open(restored);
    }, [open]),
    () => useWorkspaceStore.getState().closedItems.length > 0,
  );
  useShortcutHandler(
    "app.open_chat",
    useCallback(() => openWorkspaceRoute("/chats", open), [open]),
  );
}
