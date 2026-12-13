import {
  useWorkspaceStore,
  workspaceSurfaceFromRoute,
  type DockDropZone,
  type WorkspaceView,
} from "@/features/app-windows";

export function openWorkspaceRoute(route: string, onOpen: (view: WorkspaceView) => void) {
  const surface = workspaceSurfaceFromRoute(route);
  if (!surface) return;
  const workspace = useWorkspaceStore.getState();
  const view = workspace.openDestination(surface);
  if (view.route !== route) workspace.updateViewRoute(view.id, route, true);
  onOpen({ ...view, route });
}

export type OpenPlace = "tab" | "left" | "right" | "up" | "down";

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
  if (place !== "tab") useWorkspaceStore.getState().dockView(view.id, paneId, place);
  onOpen({ ...view, route });
}

export function openWorkspaceRouteAt(
  route: string,
  paneId: string,
  zone: DockDropZone,
  onOpen: (view: WorkspaceView) => void,
) {
  const surface = workspaceSurfaceFromRoute(route);
  if (!surface) return;
  const view = useWorkspaceStore.getState().addSurface({ ...surface, route });
  useWorkspaceStore.getState().dockView(view.id, paneId, zone);
  onOpen({ ...view, route });
}

export function openNewTab(onOpen: (view: WorkspaceView) => void) {
  onOpen(useWorkspaceStore.getState().newTab());
}
