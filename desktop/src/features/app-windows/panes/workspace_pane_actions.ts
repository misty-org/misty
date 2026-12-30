import { normalizeDockingLayout, validDockingLayout } from "@/shell/docking_layout";
import { traversePaneHistory } from "./pane_history";
import { layoutTabs, activateTab } from "./layout_tabs";
import {
  collapseEmptyDockLeaves,
  createDockLeaf,
  dockLeaves,
  dockTreeViews,
  findDockLeaf,
  insertDockSplit,
  splitKeepsGrid,
  mapDockLeaf,
  moveDockPane,
  normalizePaneLayout,
  removeDockLeaf,
  swapDockLeaves,
  updateDockSplitRatio,
} from "./dock_tree";
import {
  canCloseWorkspaceView,
  removeDockView,
} from "@/features/app-windows/tabs/workspace_view_operations";
import { maxWorkspacePanes } from "@/features/app-windows/tabs/workspace_views";
import {
  pushClosedWorkspaceItem,
  rememberClosedWorkspacePane,
} from "@/features/app-windows/tabs/closed_workspace_items";
import { pageHasTabs, pageOfRoute } from "@/features/app-windows/tabs/pages";
import { createDefaultWorkspaceView } from "@/features/app-windows/tabs/workspace_default_view";
import type { StoreApi } from "zustand";
import type { WorkspaceStore } from "@/features/app-windows/tabs/use_workspace_store";
import { withLayout } from "@/features/app-windows/tabs/workspace_layout_update";

export function workspacePaneActions(
  set: StoreApi<WorkspaceStore>["setState"],
  get: () => WorkspaceStore,
): Pick<
  WorkspaceStore,
  | "navigatePane"
  | "moveView"
  | "dockView"
  | "dockViews"
  | "splitPane"
  | "closePane"
  | "movePane"
  | "swapPanes"
  | "setWindowDockingLayout"
  | "updateSplitRatio"
> {
  return {
    navigatePane: (delta, paneId) => {
      const current = get(),
        pane = findDockLeaf(current.layout.root, paneId ?? current.layout.focusedPaneId);
      if (!pane) return null;
      const next = traversePaneHistory(pane, delta);
      if (!next) return null;
      set(
        withLayout(current, {
          ...current.layout,
          root: mapDockLeaf(current.layout.root, pane.id, () => next),
          focusedPaneId: pane.id,
        }),
      );
      return next.views.find((view) => view.id === next.activeViewId) ?? next.views[0] ?? null;
    },
    moveView: (tabId, paneId, index) => get().dockView(tabId, paneId, "center", index),
    dockView: (tabId, paneId, zone, index) => get().dockViews([tabId], paneId, zone, index),
    dockViews: (tabIds, paneId, zone, index) => {
      const current = get();
      if (tabIds.length !== 1) return false;
      const source = layoutTabs(current.layout).find((tab) =>
        dockTreeViews(tab.root).some((view) => view.id === tabIds[0]),
      );
      const targetTab = layoutTabs(current.layout).find((tab) =>
        dockLeaves(tab.root).some((pane) => pane.id === paneId),
      );
      const target = targetTab && findDockLeaf(targetTab.root, paneId);
      const sourcePane =
        source &&
        dockLeaves(source.root).find((pane) => pane.views.some((view) => view.id === tabIds[0]));
      const moving = sourcePane?.views.find((view) => view.id === tabIds[0]);
      if (!source || !targetTab || !target || !moving || !sourcePane) return false;
      const samePane = sourcePane.id === paneId;
      if (samePane) {
        if (sourcePane.views.length < 2) return false;
        if (zone === "center") {
          if (index === undefined) return false;
          const views = sourcePane.views.filter((view) => view.id !== moving.id);
          views.splice(index, 0, moving);
          const root = mapDockLeaf(source.root, paneId, (pane) => ({ ...pane, views }));
          const tabs = layoutTabs(current.layout).map((tab) =>
            tab.id === source.id ? { ...tab, root } : tab,
          );
          set(
            withLayout(
              current,
              activateTab({ ...current.layout, tabs }, current.layout.activeTabId ?? source.id),
            ),
          );
          return true;
        }
      }
      if (zone !== "center" && dockLeaves(targetTab.root).length >= maxWorkspacePanes) return false;
      if (zone !== "center" && !splitKeepsGrid(targetTab.root, paneId, zone)) return false;
      const same = source.id === targetTab.id;
      let sourceRoot = source.root;
      let targetRoot = targetTab.root;
      const shown = target.views.find((view) => view.id === target.activeViewId) ?? target.views[0];
      const page = pageOfRoute(moving.route);
      const joins =
        !shown || shown.placeholder || (pageHasTabs(page) && pageOfRoute(shown.route) === page);
      if (zone === "center" && joins) {
        sourceRoot = removeDockView(sourceRoot, moving.id);
        targetRoot = mapDockLeaf(same ? sourceRoot : targetRoot, paneId, (pane) => {
          const views = pane.views.filter((view) => !view.placeholder);
          views.splice(index ?? views.length, 0, moving);
          return { ...pane, views, activeViewId: moving.id };
        });
      } else if (zone === "center") {
        // Two pages never share a row of tabs, so their panes trade places.
        sourceRoot = mapDockLeaf(sourceRoot, sourcePane.id, (pane) => ({
          ...pane,
          views: target.views,
          activeViewId: target.activeViewId,
          history: target.history,
        }));
        targetRoot = mapDockLeaf(same ? sourceRoot : targetRoot, paneId, (pane) => ({
          ...pane,
          views: sourcePane.views,
          activeViewId: moving.id,
          history: sourcePane.history,
        }));
      } else {
        sourceRoot = removeDockView(sourceRoot, moving.id);
        targetRoot = insertDockSplit(
          same ? sourceRoot : targetRoot,
          paneId,
          sourcePane.views.length > 1 ? createDockLeaf([moving]) : sourcePane,
          zone,
        );
      }
      const destinationRoot = collapseEmptyDockLeaves(targetRoot)!;
      const sourceRemaining = collapseEmptyDockLeaves(sourceRoot);
      const destinationPane = dockLeaves(destinationRoot).find((pane) =>
        pane.views.some((view) => view.id === moving.id),
      )!;
      const tabs = layoutTabs(current.layout).flatMap((tab) => {
        if (tab.id === targetTab.id)
          return [{ ...tab, root: destinationRoot, focusedPaneId: destinationPane.id }];
        if (tab.id !== source.id) return [tab];
        return sourceRemaining
          ? [
              {
                ...tab,
                root: sourceRemaining,
                focusedPaneId: findDockLeaf(sourceRemaining, tab.focusedPaneId)
                  ? tab.focusedPaneId
                  : dockLeaves(sourceRemaining)[0].id,
              },
            ]
          : [];
      });
      set(withLayout(current, activateTab({ ...current.layout, tabs }, targetTab.id)));
      return true;
    },
    splitPane: (paneId, direction, tabId) => {
      const current = get();
      if (tabId) {
        if (!get().dockView(tabId, paneId, direction)) return null;
        return (
          dockLeaves(get().layout.root).find((pane) => pane.views.some((tab) => tab.id === tabId))
            ?.id ?? null
        );
      }
      if (dockLeaves(current.layout.root).length >= maxWorkspacePanes) return null;
      const pane = findDockLeaf(current.layout.root, paneId);
      if (!pane || !splitKeepsGrid(current.layout.root, paneId, direction)) return null;
      const leaf = createDockLeaf([createDefaultWorkspaceView()]);
      set({
        ...withLayout(current, {
          ...current.layout,
          root: normalizePaneLayout(insertDockSplit(current.layout.root, paneId, leaf, direction)),
          focusedPaneId: leaf.id,
        }),
      });
      return leaf.id;
    },
    closePane: (paneId) => {
      const current = get();
      const pane = findDockLeaf(current.layout.root, paneId);
      const view = pane?.views.find((item) => item.id === pane.activeViewId) ?? pane?.views[0];
      const root = removeDockLeaf(current.layout.root, paneId);
      if (!pane || !view || !root) return false;
      if (!pane.views.every((item) => canCloseWorkspaceView(item))) return false;
      const owner = layoutTabs(current.layout).find((tab) => findDockLeaf(tab.root, paneId));
      set({
        ...withLayout(current, {
          ...current.layout,
          root,
          focusedPaneId: findDockLeaf(root, current.layout.focusedPaneId)
            ? current.layout.focusedPaneId
            : dockLeaves(root)[0].id,
        }),
        closedItems: pushClosedWorkspaceItem(current.closedItems, {
          ...rememberClosedWorkspacePane(current.layout, pane, view, current.activeWindowId),
          tabId: owner?.id,
        }),
      });
      return true;
    },
    movePane: (paneId, direction, targetPaneId) => {
      const current = get();
      const root = moveDockPane(current.layout.root, paneId, direction, targetPaneId);
      if (root === current.layout.root) return false;
      set({ ...withLayout(current, { ...current.layout, root, focusedPaneId: paneId }) });
      return true;
    },
    swapPanes: (firstPaneId, secondPaneId) => {
      const current = get();
      const root = swapDockLeaves(
        normalizePaneLayout(current.layout.root),
        firstPaneId,
        secondPaneId,
      );
      if (root === current.layout.root) return false;
      set({ ...withLayout(current, { ...current.layout, root, focusedPaneId: secondPaneId }) });
      return true;
    },
    setWindowDockingLayout: (dockingLayout) => {
      if (!validDockingLayout(dockingLayout)) return;
      set({ dockingLayout: normalizeDockingLayout(dockingLayout) });
    },
    updateSplitRatio: (splitId, ratio) => {
      set((current) => {
        const root = updateDockSplitRatio(current.layout.root, splitId, ratio);
        return root === current.layout.root
          ? current
          : withLayout(current, { ...current.layout, root });
      });
    },
  };
}
