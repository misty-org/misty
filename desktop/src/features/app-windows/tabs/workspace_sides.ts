import {
  initialWorkspaceLayout,
  normalizeWorkspaceLayout,
} from "@/features/app-windows/profiles/windows";
import {
  activateTab,
  activeLayoutView,
  layoutTabs,
} from "@/features/app-windows/panes/layout_tabs";
import type { ClosedWorkspaceItem } from "./closed_workspace_items";
import { spaceOfRoute } from "./route_space";
import { spaceWorkspaceToolFromRoute, workspaceSurfaceFromRoute } from "./route_surface";
import { spaceWindow, useSpaceWindowStore, type SpaceWindowIdentity } from "./space_window";
import { useWorkspaceStore } from "./use_workspace_store";
import type {
  WorkspaceDockNode,
  WorkspaceGroupKey,
  WorkspaceLayout,
  WorkspacePane,
  WorkspaceView,
} from "./workspace_views";

export type WorkspaceSide = string;
/** The side of a window without a Space, before the first one is joined. */
const noSpaceSide = "none";

export interface AsideWorkspace {
  layout: WorkspaceLayout;
  lastUsedViewByGroup: Partial<Record<WorkspaceGroupKey, string>>;
  closedItems: ClosedWorkspaceItem[];
}

export const sideOf = (identity: SpaceWindowIdentity): WorkspaceSide => identity.key;

export function emptyAsideWorkspace(): AsideWorkspace {
  return {
    layout: normalizeWorkspaceLayout(initialWorkspaceLayout()),
    lastUsedViewByGroup: {},
    closedItems: [],
  };
}

function retargetSpaceRoute(route: string, spaceId: string): string | null {
  const currentSpace = spaceOfRoute(route);
  if (!currentSpace || currentSpace === spaceId) return null;
  const path = route.split(/[?#]/)[0] ?? "";
  if (!path.startsWith("/spaces/")) return null;
  const encoded = encodeURIComponent(spaceId);
  const tool = spaceWorkspaceToolFromRoute(path);
  if (tool === "artifacts") return `/spaces/${encoded}/artifacts`;
  if (tool === "tasks") return `/spaces/${encoded}/tasks`;
  return `/spaces/${encoded}/chat`;
}

function retargetViewToSpace(view: WorkspaceView, spaceId: string): WorkspaceView {
  if (view.placeholder) return view;
  const nextRoute = retargetSpaceRoute(view.route, spaceId);
  if (!nextRoute) return view;
  const surface = workspaceSurfaceFromRoute(nextRoute);
  if (!surface) return view;
  return {
    ...view,
    route: nextRoute,
    surfaceId: surface.surfaceId,
    groupKey: surface.groupKey,
    title: surface.title,
    state: {},
    history: undefined,
  };
}

function retargetPaneToSpace(
  pane: WorkspacePane,
  spaceId: string,
  retargetedGroups: Map<WorkspaceView, WorkspaceView>,
): WorkspacePane {
  const touchedRoutes = new Set<string>();
  const mapped = pane.views.map((view) => {
    const next = retargetViewToSpace(view, spaceId);
    if (next !== view) {
      touchedRoutes.add(next.route);
      retargetedGroups.set(view, next);
    }
    return next;
  });
  if (!touchedRoutes.size) return pane;

  // If multiple views collapsed to the same Space route in one pane (for example two channel tabs),
  // keep the active or most recently focused one.
  const keptByRoute = new Map<string, WorkspaceView>();
  for (const view of mapped) {
    if (!touchedRoutes.has(view.route)) continue;
    const existing = keptByRoute.get(view.route);
    if (!existing) {
      keptByRoute.set(view.route, view);
      continue;
    }
    const existingActive = existing.id === pane.activeViewId;
    const viewActive = view.id === pane.activeViewId;
    if (viewActive || (!existingActive && view.lastFocusedAt > existing.lastFocusedAt)) {
      keptByRoute.set(view.route, view);
    }
  }
  const views = mapped.filter((view) => {
    const chosen = keptByRoute.get(view.route);
    return !chosen || chosen.id === view.id;
  });
  for (const [before, after] of retargetedGroups) {
    const chosen = keptByRoute.get(after.route);
    if (chosen && chosen.id !== after.id) retargetedGroups.set(before, chosen);
  }
  const activeViewId =
    pane.activeViewId && views.some((view) => view.id === pane.activeViewId)
      ? pane.activeViewId
      : (views[0]?.id ?? null);
  const { history: _history, ...rest } = pane;
  return { ...rest, views, activeViewId };
}

function retargetNodeToSpace(
  node: WorkspaceDockNode,
  spaceId: string,
  retargetedGroups: Map<WorkspaceView, WorkspaceView>,
): WorkspaceDockNode {
  if (node.type === "leaf") return retargetPaneToSpace(node, spaceId, retargetedGroups);
  const first = retargetNodeToSpace(node.first, spaceId, retargetedGroups);
  const second = retargetNodeToSpace(node.second, spaceId, retargetedGroups);
  return first === node.first && second === node.second ? node : { ...node, first, second };
}

function retargetWorkspaceToSpace(
  layout: WorkspaceLayout,
  lastUsedViewByGroup: Partial<Record<WorkspaceGroupKey, string>>,
  spaceId: string,
): {
  layout: WorkspaceLayout;
  lastUsedViewByGroup: Partial<Record<WorkspaceGroupKey, string>>;
} {
  const retargeted = new Map<WorkspaceView, WorkspaceView>();
  let nextLayout = layout;
  if (!layout.tabs?.length) {
    const root = retargetNodeToSpace(layout.root, spaceId, retargeted);
    if (root !== layout.root) nextLayout = { ...layout, root };
  } else {
    let changed = false;
    const tabs = layoutTabs(layout).map((tab) => {
      const root = retargetNodeToSpace(tab.root, spaceId, retargeted);
      if (root === tab.root) return tab;
      changed = true;
      return { ...tab, root };
    });
    if (changed) {
      nextLayout = activateTab({ ...layout, tabs }, layout.activeTabId ?? tabs[0].id);
    }
  }
  if (!retargeted.size) return { layout: nextLayout, lastUsedViewByGroup };

  const nextLastUsed: Partial<Record<WorkspaceGroupKey, string>> = { ...lastUsedViewByGroup };
  for (const [before, after] of retargeted) {
    if (nextLastUsed[before.groupKey] === before.id) {
      delete nextLastUsed[before.groupKey];
    }
    nextLastUsed[after.groupKey] = after.id;
  }
  return { layout: nextLayout, lastUsedViewByGroup: nextLastUsed };
}

/**
 * Updates the workspace's active Space context in place without swapping away from the current
 * page or hiding personal tabs. Space-scoped tabs (`/spaces/<old>/...`) retarget to the matching
 * section of the new Space so Social, Library and Tasks rehydrate cleanly.
 */
export function showWorkspaceSide(side: WorkspaceSide) {
  const state = useWorkspaceStore.getState();
  if (state.side === side && !state.asides) return;
  if (!state.side || side === noSpaceSide) {
    useWorkspaceStore.setState({ side, asides: undefined });
    return;
  }
  const previousActiveRoute = activeLayoutView(state.layout)?.route ?? null;
  const { layout, lastUsedViewByGroup } = retargetWorkspaceToSpace(
    state.layout,
    state.lastUsedViewByGroup,
    side,
  );
  useWorkspaceStore.setState({
    side,
    layout,
    lastUsedViewByGroup,
    asides: undefined,
  });
  const nextActiveRoute = activeLayoutView(layout)?.route ?? null;
  if (nextActiveRoute && nextActiveRoute !== previousActiveRoute) {
    window.dispatchEvent(new Event("misty:workspace-projection-applied"));
  }
}

export function startWorkspaceSides(): () => void {
  const follow = () => showWorkspaceSide(sideOf(spaceWindow()));
  follow();
  const stopWindow = useSpaceWindowStore.subscribe((state, previous) => {
    if (state.identity !== previous.identity) follow();
  });
  const stopStore = useWorkspaceStore.subscribe((state) => {
    if (state.side !== sideOf(spaceWindow())) follow();
  });
  return () => {
    stopWindow();
    stopStore();
  };
}
