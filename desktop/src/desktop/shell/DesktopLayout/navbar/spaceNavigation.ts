import {
  activeLayoutView,
  allLayoutPanes,
  allLayoutViews,
  enterSpaceOfRoute,
  pageHasTabs,
  pageOfRoute,
  pressAsksForNewTab,
  useWorkspaceStore,
  workspaceSurfaceFromRoute,
  type DockDropZone,
  type WorkspaceView,
} from "@/features/app-windows";
import { useSpacesStore } from "@/features/spaces";

const joined = (spaceId: string) =>
  useSpacesStore.getState().spaces.some((space) => space.id === spaceId);

/** Takes the window to the Space of what is about to open, so a link never shows another Space's page.
 * Build is personal across all Spaces, so opening a Build thread never switches Space. */
export function enterSpaceOf(route: string) {
  if (!isWorkRoute(route)) enterSpaceOfRoute(route, joined);
}

/** Opens a place as a tab of its own in its page, or goes to the tab that already shows it.
 * With `another`, it opens again even then. */
export function openWorkspaceRouteInTab(
  route: string,
  onOpen: (view: WorkspaceView) => void,
  paneId?: string,
  another = false,
) {
  enterSpaceOf(route);
  const surface = workspaceSurfaceFromRoute(route);
  if (surface)
    onOpen(useWorkspaceStore.getState().addTab({ ...surface, route, paneId, forceNew: another }));
}

const asksForTab = (route: string) => pressAsksForNewTab() && pageHasTabs(pageOfRoute(route));

export function openWorkspaceRoute(route: string, onOpen: (view: WorkspaceView) => void) {
  if (asksForTab(route)) return openWorkspaceRouteInTab(route, onOpen);
  enterSpaceOf(route);
  const surface = workspaceSurfaceFromRoute(route);
  if (surface) onOpen(useWorkspaceStore.getState().openDestination({ ...surface, route }));
}

export function openSidebarRoute(route: string, onOpen: (view: WorkspaceView) => void) {
  if (asksForTab(route)) return openWorkspaceRouteInTab(route, onOpen);
  enterSpaceOf(route);
  const surface = workspaceSurfaceFromRoute(route);
  if (!surface) return;
  const view = useWorkspaceStore.getState().openSidebarDestination({ ...surface, route });
  if (view) onOpen(view);
}

export type OpenPlace = "left" | "right" | "up" | "down";

export function openWorkspaceRouteIn(
  route: string,
  place: OpenPlace,
  onOpen: (view: WorkspaceView) => void,
) {
  enterSpaceOf(route);
  splitWithRoute(route, useWorkspaceStore.getState().layout.focusedPaneId, place, onOpen);
}

function splitWithRoute(
  route: string,
  paneId: string,
  place: OpenPlace,
  onOpen: (view: WorkspaceView) => void,
) {
  const surface = workspaceSurfaceFromRoute(route);
  if (!surface) return;
  const store = useWorkspaceStore.getState();
  // A tab that already shows it moves over, unless the pane being split has nothing else.
  const open = allLayoutViews(store.layout).find(
    (view) => !view.placeholder && view.route === route,
  );
  if (open && store.dockView(open.id, paneId, place)) return onOpen(open);
  const view = useWorkspaceStore.getState().addSurface({ ...surface, route });
  useWorkspaceStore.getState().dockView(view.id, paneId, place);
  onOpen({ ...view, route });
}

export function openWorkspaceRouteAt(
  route: string,
  paneId: string,
  zone: DockDropZone,
  onOpen: (view: WorkspaceView) => void,
) {
  enterSpaceOf(route);
  if (zone !== "center") return splitWithRoute(route, paneId, zone, onOpen);
  const store = useWorkspaceStore.getState();
  const open = allLayoutViews(store.layout).find(
    (view) => !view.placeholder && view.route === route,
  );
  const here = allLayoutPanes(store.layout).find((pane) => pane.id === paneId);
  if (open && !here?.views.includes(open) && store.moveView(open.id, paneId)) return onOpen(open);
  openWorkspaceRouteInTab(route, onOpen, paneId);
}

const WORK_ROUTE_PREFIXES = ["/build", "/bots", "/automations"];

function isWorkRoute(route: string): boolean {
  const path = route.split(/[?#]/)[0] ?? "";
  return WORK_ROUTE_PREFIXES.some((prefix) => path === prefix || path.startsWith(prefix + "/"));
}

/** Moves between the threads of Build, or the conversations of Bots, in the open tab. One that has
 * a tab of its own is shown there. Back returns to the one before. */
export function openWorkPage(route: string, onOpen: (view: WorkspaceView) => void) {
  if (asksForTab(route)) return openWorkspaceRouteInTab(route, onOpen);
  enterSpaceOf(route);
  const surface = workspaceSurfaceFromRoute(route);
  if (!surface) return;
  const store = useWorkspaceStore.getState();
  const active = activeLayoutView(store.layout);
  if (
    active &&
    !active.placeholder &&
    isWorkRoute(active.route) &&
    pageOfRoute(active.route) === pageOfRoute(route)
  ) {
    const open = allLayoutViews(store.layout).find((view) => view.route === route);
    if (open && open.id !== active.id && active.route !== route) return onOpen(open);
    if (active.route !== route) store.updateViewRoute(active.id, route);
    onOpen({ ...active, route });
    return;
  }
  openSidebarRoute(route, onOpen);
}
