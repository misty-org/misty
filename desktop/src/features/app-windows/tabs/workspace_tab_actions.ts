import {
  activeLayoutView,
  appendTab,
  emptyTab,
  isEmptyTab,
  layoutTabs,
  activateTab,
  singleViewTab,
} from "@/features/app-windows/panes/layout_tabs";
import {
  collapseEmptyDockLeaves,
  dockLeaves,
  dockTreeViews,
  findDockLeaf,
  mapDockLeaf,
} from "@/features/app-windows/panes/dock_tree";
import type { WorkspaceGroupKey, WorkspaceLayout, WorkspaceTab } from "./workspace_views";
import {
  canCloseWorkspaceView,
  lastUsedUpdatesForView,
  nextWorkspaceFocusTimestamp,
  removeDockView,
} from "./workspace_view_operations";
import {
  joinsOpenPane,
  pushClosedWorkspaceItem,
  rememberClosedWorkspaceView,
  restoreClosedWorkspaceItem,
} from "./closed_workspace_items";
import { pageOfTab, sameTabStrip } from "./pages";
import { maxWorkspacePanes } from "./workspace_views";
import type { StoreApi } from "zustand";
import type { WorkspaceStore } from "./use_workspace_store";
import { withLayout } from "./workspace_layout_update";

export function workspaceTabActions(
  set: StoreApi<WorkspaceStore>["setState"],
  get: () => WorkspaceStore,
): Pick<
  WorkspaceStore,
  | "focusPane"
  | "focusView"
  | "selectTab"
  | "moveTab"
  | "separateTabSplits"
  | "closeTab"
  | "closeView"
  | "reopenClosedView"
  | "clearClosedViews"
> {
  return {
    focusPane: (paneId) => {
      const current = get();
      const pane = findDockLeaf(current.layout.root, paneId);
      if (!pane) return false;
      const tab =
        pane.views.find((candidate) => candidate.id === pane.activeViewId) ?? pane.views[0];
      if (tab) return get().focusView(tab.id);
      if (current.layout.focusedPaneId === paneId) return true;
      set(
        withLayout(current, {
          ...current.layout,
          focusedPaneId: paneId,
        }),
      );
      return true;
    },
    focusView: (tabId) => {
      const current = get();
      const ownerTab = layoutTabs(current.layout).find((tab) =>
        dockTreeViews(tab.root).some((view) => view.id === tabId),
      );
      if (!ownerTab) return false;
      const switched = ownerTab.id !== current.layout.activeTabId;
      const baseLayout = switched ? activateTab(current.layout, ownerTab.id) : current.layout;
      const pane = dockLeaves(baseLayout.root).find((candidate) =>
        candidate.views.some((tab) => tab.id === tabId),
      );
      const tab = pane?.views.find((candidate) => candidate.id === tabId);
      if (!pane || !tab) return false;
      const updates = lastUsedUpdatesForView(tab, tabId);
      if (!switched && baseLayout.focusedPaneId === pane.id && pane.activeViewId === tabId) {
        if (
          (Object.keys(updates) as WorkspaceGroupKey[]).every(
            (key) => current.lastUsedViewByGroup[key] === updates[key],
          )
        ) {
          return true;
        }
        set({ lastUsedViewByGroup: { ...current.lastUsedViewByGroup, ...updates } });
        return true;
      }
      const now = nextWorkspaceFocusTimestamp(baseLayout);
      set({
        ...withLayout(current, {
          ...baseLayout,
          focusedPaneId: pane.id,
          root: mapDockLeaf(baseLayout.root, pane.id, (candidate) => ({
            ...candidate,
            activeViewId: tabId,
            views: candidate.views.map((item) =>
              item.id === tabId ? { ...item, lastFocusedAt: now } : item,
            ),
          })),
        }),
        lastUsedViewByGroup: { ...current.lastUsedViewByGroup, ...updates },
      });
      return true;
    },
    selectTab: (id) => {
      const current = get();
      const selected = layoutTabs(current.layout).find((tab) => tab.id === id);
      if (!selected) return null;
      const view = activeLayoutView(selected);
      if (view) get().focusView(view.id);
      else set(withLayout(current, activateTab(current.layout, id)));
      return view;
    },
    moveTab: (id, toIndex, subsetIds) => {
      const current = get();
      const tabs = layoutTabs(current.layout);
      const from = tabs.findIndex((tab) => tab.id === id);
      if (from < 0) return false;
      const moving = tabs[from]!;
      if (subsetIds && subsetIds.length > 0) {
        const subset = subsetIds.filter((candidate) => candidate !== id);
        const clamped = Math.max(0, Math.min(toIndex, subset.length));
        const nextTabs = tabs.filter((tab) => tab.id !== id);
        const anchorId = subset[clamped];
        let insertAt = nextTabs.length;
        if (anchorId) {
          const idx = nextTabs.findIndex((tab) => tab.id === anchorId);
          if (idx >= 0) insertAt = idx;
        } else if (subset.length > 0) {
          const lastIdx = nextTabs.findIndex((tab) => tab.id === subset[subset.length - 1]);
          if (lastIdx >= 0) insertAt = lastIdx + 1;
        }
        nextTabs.splice(insertAt, 0, moving);
        set(
          withLayout(
            current,
            activateTab({ ...current.layout, tabs: nextTabs }, current.layout.activeTabId ?? id),
          ),
        );
        return true;
      }
      const nextTabs = tabs.filter((tab) => tab.id !== id);
      const clamped = Math.max(0, Math.min(toIndex, nextTabs.length));
      nextTabs.splice(clamped, 0, moving);
      set(
        withLayout(
          current,
          activateTab({ ...current.layout, tabs: nextTabs }, current.layout.activeTabId ?? id),
        ),
      );
      return true;
    },
    separateTabSplits: (id) => {
      const current = get();
      const tabs = layoutTabs(current.layout);
      const at = tabs.findIndex((tab) => tab.id === id);
      if (at < 0) return false;
      const target = tabs[at]!;
      const panes = dockLeaves(target.root);
      if (panes.length < 2) return false;
      const separated = panes.map((pane, idx) => {
        const view = pane.views.find((v) => v.id === pane.activeViewId) ?? pane.views[0]!;
        return idx === 0
          ? { id: target.id, root: pane, focusedPaneId: pane.id }
          : singleViewTab(view);
      });
      const focusedIndex = Math.max(
        0,
        panes.findIndex((pane) => pane.id === target.focusedPaneId),
      );
      const nextTabs = [...tabs.slice(0, at), ...separated, ...tabs.slice(at + 1)];
      const activeId =
        current.layout.activeTabId === id
          ? (separated[focusedIndex]?.id ?? separated[0]!.id)
          : (current.layout.activeTabId ?? separated[0]!.id);
      set(withLayout(current, activateTab({ ...current.layout, tabs: nextTabs }, activeId)));
      return true;
    },
    closeTab: (id) => {
      if (!canCloseWorkspaceView()) return false;
      const current = get(),
        tabs = layoutTabs(current.layout);
      const closing = tabs.find((tab) => tab.id === id);
      if (!closing || dockTreeViews(closing.root).some((view) => !canCloseWorkspaceView(view)))
        return false;
      const view = activeLayoutView(closing);
      const closingActive = closing.id === current.layout.activeTabId;
      let remaining = tabs.filter((tab) => tab.id !== id && !isEmptyTab(tab));
      const closingPage = pageOfTab(closing);
      const sameStripRemaining = closingPage
        ? remaining.filter((tab) => sameTabStrip(pageOfTab(tab), closingPage))
        : [];
      let next: WorkspaceTab;
      if (!remaining.length) {
        next = emptyTab();
        remaining = [next];
      } else if (closingActive && closingPage && !sameStripRemaining.length) {
        next = emptyTab();
        remaining = [...remaining, next];
      } else {
        const pool = sameStripRemaining.length ? sameStripRemaining : remaining;
        next =
          remaining.find((tab) => tab.id === current.layout.activeTabId) ??
          [...pool].sort(
            (a, b) =>
              Math.max(...dockTreeViews(b.root).map((view) => view.lastFocusedAt)) -
              Math.max(...dockTreeViews(a.root).map((view) => view.lastFocusedAt)),
          )[0]!;
      }
      set({
        ...withLayout(current, activateTab({ ...current.layout, tabs: remaining }, next.id)),
        closedItems: view
          ? pushClosedWorkspaceItem(current.closedItems, {
              view,
              windowId: current.activeWindowId,
              paneId: closing.focusedPaneId,
              tab: closing,
            })
          : current.closedItems,
      });
      return true;
    },
    closeView: (tabId, paneId) => {
      const current = get();
      const owner = layoutTabs(current.layout).find((tab) =>
        dockTreeViews(tab.root).some((view) => view.id === tabId),
      );
      if (!owner) return false;
      if (dockTreeViews(owner.root).length === 1) return get().closeTab(owner.id);
      const pane = dockLeaves(owner.root).find(
        (pane) => (!paneId || pane.id === paneId) && pane.views.some((view) => view.id === tabId),
      );
      const view = pane?.views.find((view) => view.id === tabId);
      if (!pane || !view || !canCloseWorkspaceView(view)) return false;
      const root = collapseEmptyDockLeaves(removeDockView(owner.root, tabId));
      if (!root) return false;
      const updated = {
        ...owner,
        root,
        focusedPaneId: findDockLeaf(root, owner.focusedPaneId)?.id ?? dockLeaves(root)[0].id,
      };
      const layout = {
        ...current.layout,
        tabs: layoutTabs(current.layout).map((tab) => (tab.id === owner.id ? updated : tab)),
      };
      set({
        ...withLayout(current, activateTab(layout, current.layout.activeTabId ?? owner.id)),
        closedItems: pushClosedWorkspaceItem(current.closedItems, {
          ...rememberClosedWorkspaceView(owner, view, current.activeWindowId),
          tabId: owner.id,
        }),
      });
      return true;
    },
    reopenClosedView: (index = 0) => {
      const current = get();
      const closed = current.closedItems[index];
      if (!closed) return null;
      const closedTabs = current.closedItems.filter((_, position) => position !== index);
      let layout: WorkspaceLayout;
      if (closed.tab) layout = appendTab(current.layout, closed.tab);
      else {
        const owner = layoutTabs(current.layout).find((tab) => tab.id === closed.tabId);
        if (
          owner &&
          (joinsOpenPane(owner, closed) || dockLeaves(owner.root).length < maxWorkspacePanes)
        ) {
          const restored = restoreClosedWorkspaceItem(owner, closed, closed.view);
          const updated = {
            ...owner,
            root: restored.root,
            focusedPaneId: restored.focusedPaneId,
          };
          layout = activateTab(
            {
              ...current.layout,
              tabs: layoutTabs(current.layout).map((tab) => (tab.id === owner.id ? updated : tab)),
            },
            owner.id,
          );
        } else {
          const restored = singleViewTab(closed.view);
          if (closed.pane && closed.panePlacement) {
            restored.root = closed.pane;
            restored.focusedPaneId = closed.pane.id;
          }
          layout = appendTab(current.layout, restored);
        }
      }
      set({ ...withLayout(current, layout), closedItems: closedTabs });
      get().focusView(closed.view.id);
      return closed.view;
    },
    clearClosedViews: () => {
      if (get().closedItems.length) set({ closedItems: [] });
    },
  };
}
