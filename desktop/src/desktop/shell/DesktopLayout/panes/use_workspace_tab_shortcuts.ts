import { useCallback } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { useShortcutHandler } from "@/features/shortcuts";
import {
  canCloseWorkspaceView,
  dockLeaves,
  findDockLeaf,
  layoutTabs,
  pageOfTab,
  sameTabStrip,
  useWorkspaceStore,
  type WorkspaceView,
} from "@/features/app-windows";
import { openWorkspaceRoute } from "@/desktop/shell/DesktopLayout/navbar/space_navigation";

const currentPageState = () => {
  const { layout } = useWorkspaceStore.getState();
  const tabs = layoutTabs(layout);
  const activeTab = tabs.find((item) => item.id === layout.activeTabId) ?? tabs[0];
  const page = activeTab ? pageOfTab(activeTab) : null;
  const pageTabs = page ? tabs.filter((item) => sameTabStrip(pageOfTab(item), page)) : [];
  const pane = findDockLeaf(layout.root, layout.focusedPaneId);
  const view = pane?.views.find((item) => item.id === pane.activeViewId) ?? pane?.views[0];
  return { activeTab, pageTabs, pane, view, split: dockLeaves(layout.root).length > 1 };
};

const hasSeveralTabs = () => currentPageState().pageTabs.length > 1;

/**
 * Tab and split shortcuts for the active page. Closing while split closes only the focused split
 * panel; closing a single-pane tab closes the tab, leaving no tabs when it was the last one.
 */
export function useWorkspaceTabShortcuts(navigateToActiveLayoutTab: () => void) {
  const location = useLocation();
  const navigate = useNavigate();
  const closeTab = useCallback(() => {
    const { activeTab, pane, split } = currentPageState();
    const store = useWorkspaceStore.getState();
    if (split && pane) {
      if (store.closePane(pane.id)) navigateToActiveLayoutTab();
      return;
    }
    if (activeTab && store.closeTab(activeTab.id)) navigateToActiveLayoutTab();
  }, [navigateToActiveLayoutTab]);
  const canCloseTab = useCallback(() => {
    const { view, split } = currentPageState();
    return (split || Boolean(view && !view.placeholder)) && canCloseWorkspaceView(view);
  }, []);
  const open = useCallback(
    (view: WorkspaceView) => {
      if (`${location.pathname}${location.search}` !== view.route)
        navigate(view.route, { replace: true });
    },
    [location.pathname, location.search, navigate],
  );
  const step = (direction: 1 | -1) => () => {
    const { activeTab, pageTabs } = currentPageState();
    if (!activeTab || pageTabs.length < 2) return;
    const at = pageTabs.findIndex((item) => item.id === activeTab.id);
    if (at < 0) return;
    const next = pageTabs.at((at + direction) % pageTabs.length);
    if (!next) return;
    const view = useWorkspaceStore.getState().selectTab(next.id);
    if (view) open(view);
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
