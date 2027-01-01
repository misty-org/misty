import {
  allLayoutViews,
  dockTreeViews,
  layoutTabs,
  pageOfRoute,
  spaceOfRoute,
  spaceWindow,
  useWorkspaceStore,
  workspaceSurfaceFromRoute,
} from "@app/windows";
import { openRouteEvent } from "@shared/lib/openRoute";

const pathOf = (route: string) => route.split(/[?#]/)[0]!.replace(/\/+$/, "");

/** A page without its own address shows whatever part of it was open last. */
const shows = (open: string, asked: string) =>
  open === asked || (!asked.includes("?") && pathOf(open) === pathOf(asked));

const ask = (detail: { route: string; newTab: boolean; background?: boolean }) =>
  window.dispatchEvent(new CustomEvent(openRouteEvent, { detail }));

const tabOf = (viewId: string) =>
  layoutTabs(useWorkspaceStore.getState().layout).find((tab) =>
    dockTreeViews(tab.root).some((view) => view.id === viewId),
  );

const SPACE_PAGES: Record<string, string> = {
  tasks: "tasks",
  social: "chat",
  library: "artifacts",
};

/** The address of a page an agent names. Some are parts of the Space the window shows. */
export function routeOfPage(page: string, spaceId: string | undefined): string {
  const inSpace = SPACE_PAGES[page];
  if (!inSpace) return `/${page}`;
  if (!spaceId)
    throw new Error(
      `Cannot open "${page}": no Space is active in this window. Switch to a Space first.`,
    );
  return `/spaces/${encodeURIComponent(spaceId)}/${inSpace}`;
}

/** Opens a page behind what the owner looks at, and gives its view. One that is open stays where it is. */
export function openBehind(route: string): string {
  const store = useWorkspaceStore.getState();
  const open = allLayoutViews(store.layout).find(
    (view) => !view.placeholder && shows(view.route, route),
  );
  if (open) return open.id;
  const surface = workspaceSurfaceFromRoute(route);
  if (!surface) throw new Error(`"${route}" is not an address of a page in Misty.`);
  const space = pageOfRoute(route) === "work" ? null : spaceOfRoute(route);
  if (space && space !== spaceWindow().spaceId)
    throw new Error(
      "That is in another Space, and a window shows one Space at a time. Ask with show true to take the owner there.",
    );
  return store.addTab({ ...surface, route, background: true }).id;
}

/**
 * Opens a page for an agent, or goes to it when it is open, and says where it is. A new tab opens behind the one in
 * front, unless `background` is false.
 */
export function openPage(route: string, newTab: boolean, background = newTab) {
  const store = useWorkspaceStore.getState();
  const before = allLayoutViews(store.layout);
  const open = before.find((view) => shows(view.route, route));
  if (open) {
    const tab = tabOf(open.id);
    if (tab) store.selectTab(tab.id);
    store.focusView(open.id);
    ask({ route: open.route, newTab: false });
    return {
      opened: open.route,
      focused: true,
      newTab: false,
      background: false,
      tabId: tab?.id ?? null,
      viewId: open.id,
      title: open.title,
    };
  }

  ask({ route, newTab, background });
  const views = allLayoutViews(useWorkspaceStore.getState().layout).filter((view) =>
    shows(view.route, route),
  );
  const view = views.find(({ id }) => !before.some((old) => old.id === id)) ?? views[0];
  if (!view) throw new Error(`Failed to open "${route}" in the Misty workspace.`);
  return {
    opened: route,
    focused: false,
    newTab,
    background,
    tabId: tabOf(view.id)?.id ?? null,
    viewId: view.id,
    title: view.title,
  };
}
