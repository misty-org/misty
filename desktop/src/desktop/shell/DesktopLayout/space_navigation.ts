import {
  activeLayoutView,
  enterSpaceOfRoute,
  pageOfRoute,
  spaceWindow,
  switchSpaceWindow,
  useWorkspaceStore,
  workspaceSurfaceFromRoute,
  type DockDropZone,
  type WorkspaceView,
} from "@/features/app-windows";
import { useSpacesStore } from "@/features/spaces";
import { currentWorkspace, workspaceRouteId } from "./workbench/workspaces/catalog";
import { currentWorkScope } from "./workbench/workspaces/work_draft";

const joined = (spaceId: string) =>
  useSpacesStore.getState().spaces.some((space) => space.id === spaceId);

/** Takes the window to the Space of what is about to open, so a link never shows another Space's page.
 * Build is personal across all Spaces, so opening a Build thread never switches Space. */
export function enterSpaceOf(route: string) {
  if (isWorkRoute(route)) return;
  const workspace = workspaceRouteId(route);
  const spaceId = workspace && currentWorkspace(currentWorkScope(), workspace)?.spaceId;
  if (!spaceId) enterSpaceOfRoute(route, joined);
  else if (spaceId !== spaceWindow().spaceId && joined(spaceId)) switchSpaceWindow(spaceId);
}

export function openWorkspaceRoute(route: string, onOpen: (view: WorkspaceView) => void) {
  enterSpaceOf(route);
  const surface = workspaceSurfaceFromRoute(route);
  if (surface) onOpen(useWorkspaceStore.getState().openDestination({ ...surface, route }));
}

export function openSidebarRoute(route: string, onOpen: (view: WorkspaceView) => void) {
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
  enterSpaceOf(route);
  const surface = workspaceSurfaceFromRoute(route);
  if (!surface) return;
  const view = useWorkspaceStore.getState().addSurface({ ...surface, route });
  useWorkspaceStore.getState().dockView(view.id, paneId, zone);
  onOpen({ ...view, route });
}

const WORK_ROUTE_PREFIXES = ["/build", "/bots", "/work", "/workbench", "/automations"];

function isWorkRoute(route: string): boolean {
  const path = route.split(/[?#]/)[0] ?? "";
  return WORK_ROUTE_PREFIXES.some((prefix) => path === prefix || path.startsWith(prefix + "/"));
}

/** Moves between the threads of Build, or the conversations of Bots, in place. */
export function openWorkPage(route: string, onOpen: (view: WorkspaceView) => void) {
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
    if (active.route !== route) store.updateViewRoute(active.id, route, true);
    onOpen({ ...active, route });
    return;
  }
  openSidebarRoute(route, onOpen);
}
