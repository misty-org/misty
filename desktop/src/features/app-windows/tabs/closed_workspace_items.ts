import {
  createDockLeaf,
  dockLeaves,
  dockTreeViews,
  findDockLeaf,
  insertDockSplit,
  mapDockLeaf,
} from "@/features/app-windows/panes/dock_tree";
import { pageHasTabs, pageOfRoute } from "./pages";
import {
  maxWorkspacePanes,
  type DockSplitDirection,
  type WorkspaceDockNode,
  type WorkspaceLayout,
  type WorkspaceTab,
  type WorkspaceView,
  type WorkspacePane,
} from "./workspace_views";

interface ClosedPanePlacement {
  splitId: string;
  anchorNodeId: string;
  direction: DockSplitDirection;
  ratio: number;
}

export interface ClosedWorkspaceItem {
  tab?: WorkspaceTab;
  tabId?: string;
  pane?: WorkspacePane;
  view: WorkspaceView;
  windowId: string;
  paneId: string;
  panePlacement?: ClosedPanePlacement;
  /** Epoch milliseconds when this tab or pane group was closed. */
  closedAt?: number;
}

/** All views restored when reopening this closed entry (more than one for a closed pane/group). */
export function closedItemViews(item: ClosedWorkspaceItem): WorkspaceView[] {
  if (item.tab) {
    const views = dockTreeViews(item.tab.root).filter((view) => !view.placeholder);
    return views.length ? views : [item.view];
  }
  if (item.panePlacement && item.pane?.views.length) {
    const views = item.pane.views.filter((view) => !view.placeholder);
    return views.length ? views : [item.view];
  }
  return [item.view];
}

/** Records a closed item at the front, skipping empty placeholders and collapsing duplicate routes for single tabs. */
export function pushClosedWorkspaceItem(
  existing: readonly ClosedWorkspaceItem[],
  item: ClosedWorkspaceItem,
): ClosedWorkspaceItem[] {
  const views = closedItemViews(item);
  if (views.every((view) => view.placeholder || view.route === "/new")) {
    return [...existing];
  }
  const entry: ClosedWorkspaceItem = { ...item, closedAt: item.closedAt ?? Date.now() };
  const isGroup = views.length > 1;
  const filtered = isGroup
    ? existing
    : existing.filter((prev) => {
        const prevViews = closedItemViews(prev);
        if (prevViews.length > 1) return true;
        return prev.view.route !== entry.view.route;
      });
  return [entry, ...filtered].slice(0, 50);
}

export function rememberClosedWorkspaceView(
  layout: WorkspaceLayout,
  tab: WorkspaceView,
  windowId: string,
): ClosedWorkspaceItem {
  const pane = dockLeaves(layout.root).find((candidate) =>
    candidate.views.some((item) => item.id === tab.id),
  );
  return {
    view: tab,
    windowId,
    paneId: pane?.id ?? "",
    pane,
    panePlacement:
      pane?.views.length === 1 ? findClosedPanePlacement(layout.root, pane.id) : undefined,
    closedAt: Date.now(),
  };
}

/** A pane closed with everything in it, so opening it again brings all its tabs back. */
export function rememberClosedWorkspacePane(
  layout: WorkspaceLayout,
  pane: WorkspacePane,
  shown: WorkspaceView,
  windowId: string,
): ClosedWorkspaceItem {
  return {
    view: shown,
    windowId,
    paneId: pane.id,
    pane,
    panePlacement: findClosedPanePlacement(layout.root, pane.id),
    closedAt: Date.now(),
  };
}

/** The pane a closed tab goes back into, when only the tab was closed and its page still has one. */
function openPaneFor(
  layout: WorkspaceLayout,
  closed: ClosedWorkspaceItem,
): WorkspacePane | undefined {
  const page = pageOfRoute(closed.view.route);
  if (closed.panePlacement || !pageHasTabs(page)) return undefined;
  const panes = dockLeaves(layout.root).filter((pane) =>
    pane.views.some((view) => !view.placeholder && pageOfRoute(view.route) === page),
  );
  return (
    panes.find((pane) => pane.id === closed.paneId) ??
    panes.find((pane) => pane.id === layout.focusedPaneId) ??
    panes[0]
  );
}

export function joinsOpenPane(layout: WorkspaceLayout, closed: ClosedWorkspaceItem): boolean {
  return Boolean(openPaneFor(layout, closed));
}

export function restoreClosedWorkspaceItem(
  layout: WorkspaceLayout,
  closed: ClosedWorkspaceItem,
  tab: WorkspaceView,
): WorkspaceLayout {
  const home = openPaneFor(layout, closed);
  if (home) {
    const was = closed.pane?.views.findIndex((view) => view.id === tab.id) ?? -1;
    const root = mapDockLeaf(layout.root, home.id, (pane) => {
      const views = pane.views.filter((view) => view.id !== tab.id);
      views.splice(was < 0 ? views.length : was, 0, tab);
      return { ...pane, views, activeViewId: tab.id };
    });
    return { ...layout, root, focusedPaneId: home.id };
  }
  const placement = closed.panePlacement;
  // What is open again elsewhere by now isn't brought back twice.
  const openIds = new Set(dockTreeViews(layout.root).map((view) => view.id));
  const restored = placement
    ? (closed.pane?.views ?? [tab])
        .filter((view) => view.id === tab.id || !openIds.has(view.id))
        .map((view) => (view.id === tab.id ? tab : view))
    : [tab];
  if (placement && dockLeaves(layout.root).length < maxWorkspacePanes) {
    const pane = closed.pane
      ? { ...closed.pane, views: restored, activeViewId: tab.id }
      : createDockLeaf([tab]);
    if (closed.paneId) pane.id = closed.paneId;
    const root = restorePaneAtAnchor(layout.root, placement, pane);
    if (root !== layout.root) return { root, focusedPaneId: pane.id };
  }

  const anchor = findDockLeaf(layout.root, layout.focusedPaneId) ?? dockLeaves(layout.root)[0];
  const pane = closed.pane
    ? { ...closed.pane, views: restored, activeViewId: tab.id }
    : createDockLeaf([tab]);
  if (closed.paneId && !findDockLeaf(layout.root, closed.paneId)) pane.id = closed.paneId;
  return {
    ...layout,
    root: insertDockSplit(layout.root, anchor.id, pane, "right"),
    focusedPaneId: pane.id,
  };
}

function findClosedPanePlacement(
  node: WorkspaceDockNode,
  paneId: string,
): ClosedPanePlacement | undefined {
  if (node.type === "leaf") return undefined;
  if (node.first.type === "leaf" && node.first.id === paneId) {
    return placementFor(node, node.second.id, true);
  }
  if (node.second.type === "leaf" && node.second.id === paneId) {
    return placementFor(node, node.first.id, false);
  }
  return (
    findClosedPanePlacement(node.first, paneId) ?? findClosedPanePlacement(node.second, paneId)
  );
}

function placementFor(
  split: Extract<WorkspaceDockNode, { type: "split" }>,
  anchorNodeId: string,
  closedFirst: boolean,
): ClosedPanePlacement {
  return {
    splitId: split.id,
    anchorNodeId,
    direction:
      split.direction === "horizontal"
        ? closedFirst
          ? "left"
          : "right"
        : closedFirst
          ? "up"
          : "down",
    ratio: split.ratio,
  };
}

function restorePaneAtAnchor(
  node: WorkspaceDockNode,
  placement: ClosedPanePlacement,
  pane: Extract<WorkspaceDockNode, { type: "leaf" }>,
): WorkspaceDockNode {
  if (node.id === placement.anchorNodeId) {
    const paneFirst = placement.direction === "left" || placement.direction === "up";
    return {
      type: "split",
      id: placement.splitId,
      direction:
        placement.direction === "left" || placement.direction === "right"
          ? "horizontal"
          : "vertical",
      ratio: placement.ratio,
      first: paneFirst ? pane : node,
      second: paneFirst ? node : pane,
    };
  }
  if (node.type === "leaf") return node;
  const first = restorePaneAtAnchor(node.first, placement, pane);
  const second = restorePaneAtAnchor(node.second, placement, pane);
  return first === node.first && second === node.second ? node : { ...node, first, second };
}
