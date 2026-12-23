import {
  activeLayoutView,
  useWorkspaceStore,
  workspaceSurfaceFromRoute,
  type DockDropZone,
  type WorkspaceView,
} from "@/features/app-windows";

export function openWorkspaceRoute(route: string, onOpen: (view: WorkspaceView) => void) {
  const surface = workspaceSurfaceFromRoute(route);
  if (surface) onOpen(useWorkspaceStore.getState().openDestination({ ...surface, route }));
}

export function openSidebarRoute(route: string, onOpen: (view: WorkspaceView) => void) {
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
  const surface = workspaceSurfaceFromRoute(route);
  if (!surface) return;
  const workspace = useWorkspaceStore.getState();
  const paneId = workspace.layout.focusedPaneId;
  const view = workspace.addSurface({ ...surface, route });
  useWorkspaceStore.getState().dockView(view.id, paneId, place);
  onOpen({ ...view, route });
}

export function openWorkspaceRouteAt(
  route: string,
  paneId: string,
  zone: DockDropZone,
  onOpen: (view: WorkspaceView) => void,
) {
  if (zone === "center") return openWorkspaceRoute(route, onOpen);
  const surface = workspaceSurfaceFromRoute(route);
  if (!surface) return;
  const view = useWorkspaceStore.getState().addSurface({ ...surface, route });
  useWorkspaceStore.getState().dockView(view.id, paneId, zone);
  onOpen({ ...view, route });
}

const WORK_ROUTE_PREFIXES = ["/work", "/workbench", "/automations"];

function isWorkRoute(route: string): boolean {
  const path = route.split(/[?#]/)[0] ?? "";
  return WORK_ROUTE_PREFIXES.some((prefix) => path === prefix || path.startsWith(prefix + "/"));
}

/** Moves between Work's own pages in place. */
export function openWorkPage(route: string, onOpen: (view: WorkspaceView) => void) {
  const surface = workspaceSurfaceFromRoute(route);
  if (!surface) return;
  const store = useWorkspaceStore.getState();
  const active = activeLayoutView(store.layout);
  if (active && !active.placeholder && isWorkRoute(active.route)) {
    if (active.route !== route) store.updateViewRoute(active.id, route, true);
    onOpen({ ...active, route });
    return;
  }
  openSidebarRoute(route, onOpen);
}
