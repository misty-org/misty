import {
  allLayoutPanes,
  allLayoutViews,
  pageOfRoute,
  paneHistoryEntries,
  spaceWindow,
  useWorkspaceStore,
  workspaceSurfaceFromRoute,
  type MistyPage,
  type WorkspaceView,
} from "@app/windows";

export type RailSection = MistyPage;

type Open = (tab: WorkspaceView) => void;

export function revealDestination(route: string, onOpen: Open, matchSection = false) {
  const store = useWorkspaceStore.getState();
  if (store.side !== spaceWindow().key) return;
  const page = pageOfRoute(route);
  const inSection = (view: WorkspaceView) => {
    if (view.placeholder || pageOfRoute(view.route) !== page) return false;
    const path = view.route.split(/[?#]/)[0]!;
    return (
      view.route === route || (matchSection && (path === route || path.startsWith(route + "/")))
    );
  };
  const open = allLayoutViews(store.layout)
    .filter(inSection)
    .sort((a, b) => b.lastFocusedAt - a.lastFocusedAt)[0];
  if (open) {
    onOpen(open);
    return;
  }
  // Return to where this part of the page was left, such as the last direct message.
  const left = allLayoutPanes(store.layout).flatMap(paneHistoryEntries).filter(inSection).at(-1);
  const target = left?.route ?? route;
  const request = workspaceSurfaceFromRoute(target);
  if (request) onOpen(store.openSurface({ ...request, route: target }));
}

/** Goes back to a page as it was left, or opens its first view. */
export function revealPage(route: string, onOpen: Open) {
  const store = useWorkspaceStore.getState();
  if (store.side !== spaceWindow().key) return;
  const page = pageOfRoute(route);
  const open = allLayoutViews(store.layout)
    .filter((view) => !view.placeholder && pageOfRoute(view.route) === page)
    .sort((a, b) => b.lastFocusedAt - a.lastFocusedAt)[0];
  if (open) onOpen(open);
  else revealDestination(route, onOpen);
}
