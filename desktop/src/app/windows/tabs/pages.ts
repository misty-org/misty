import {
  activateTab,
  activeLayoutView,
  layoutTabs,
} from "@app/windows/panes/layoutTabs";
import { dockLeaves, dockTreeViews, mapDockLeaf } from "@app/windows/panes/dockTree";
import { workspaceViewHasUnsavedChanges } from "@app/windows/recovery/unsavedChanges";
import { desktopPageFromRoute, isLibraryPath } from "./routeSurface";
import type { WorkspaceLayout, WorkspaceTab, WorkspaceView } from "./workspaceViews";

export type MistyPage =
  | "work"
  | "bots"
  | "automations"
  | "tasks"
  | "chats"
  | "library"
  | "calendar"
  | "hub"
  | "browser"
  | "files";

export const PAGE_NAMES: Record<MistyPage, string> = {
  work: "Build",
  bots: "Bots",
  automations: "Automations",
  browser: "Browser",
  files: "Files",
  calendar: "Calendar",
  tasks: "Tasks",
  chats: "Social",
  library: "Library",
  hub: "Hub",
};

export function pageOfRoute(route: string): MistyPage {
  const [path = "", rawQuery = ""] = route.split("#")[0]!.split("?");
  const page = desktopPageFromRoute(path);
  if (
    page === "bots" ||
    page === "automations" ||
    page === "calendar" ||
    page === "browser" ||
    page === "files"
  )
    return page;
  if (page === "agent-tasks" || /^\/spaces\/[^/]+\/tasks(?:\/|$)/.test(path)) return "tasks";
  if (page === "hub" || page === "skills") return "hub";
  if (path === "/library" || path.startsWith("/library/") || isLibraryPath(path)) return "library";
  if (
    path === "/chats" ||
    path.startsWith("/chats/") ||
    /^\/spaces\/[^/]+\/(?:social|chat|voice)(?:\/|$)/.test(path)
  )
    return "chats";
  const query = new URLSearchParams(rawQuery);
  if (query.get("work") === "1" || query.has("thread")) return "work";
  return "work";
}

/** The pages that keep several places open as tabs. Browser and Files have tabs of their own. */
const pagesWithTabs: ReadonlySet<MistyPage> = new Set<MistyPage>([
  "work",
  "bots",
  "automations",
  "tasks",
  "chats",
  "library",
  "calendar",
  "hub",
]);

export function pageHasTabs(page: MistyPage): boolean {
  return pagesWithTabs.has(page);
}

function lastFocused(tab: WorkspaceTab) {
  return Math.max(0, ...dockTreeViews(tab.root).map((view) => view.lastFocusedAt));
}

function shownView(tab: WorkspaceTab): WorkspaceView | undefined {
  const active = activeLayoutView(tab);
  if (active && !active.placeholder) return active;
  return dockTreeViews(tab.root).find((view) => !view.placeholder);
}

/** Which top-level page a workspace tab belongs to, by its focused or first non-placeholder view. */
export function pageOfTab(tab: WorkspaceTab): MistyPage | null {
  const shown = shownView(tab);
  return shown ? pageOfRoute(shown.route) : null;
}

const BUILD_TAB_PAGES: ReadonlySet<MistyPage> = new Set(["work", "bots", "tasks", "automations"]);

/** Whether two pages share the same tab strip. */
export function sameTabStrip(left: MistyPage | null, right: MistyPage | null): boolean {
  return (
    left !== null &&
    right !== null &&
    (left === right || (BUILD_TAB_PAGES.has(left) && BUILD_TAB_PAGES.has(right)))
  );
}

/**
 * Ensures every split pane holds at most one view (no nested tab bars inside split panes) by
 * promoting any extra views in a pane into their own tabs of the same page, while keeping
 * non-tabbed pages (Browser, Files) to a single tab.
 */
export function unpackNestedPaneViews(layout: WorkspaceLayout): WorkspaceLayout {
  const tabs = layoutTabs(layout);
  let changed = false;
  const unpacked: WorkspaceTab[] = [];

  for (const tab of tabs) {
    const extras: WorkspaceView[] = [];
    let root = tab.root;
    for (const pane of dockLeaves(tab.root)) {
      if (pane.views.length <= 1) continue;
      const keep = pane.views.find((view) => view.id === pane.activeViewId) ?? pane.views[0]!;
      const rest = pane.views.filter((view) => view.id !== keep.id && !view.placeholder);
      extras.push(...rest);
      changed = true;
      root = mapDockLeaf(root, pane.id, (leaf) => ({
        ...leaf,
        views: [keep],
        activeViewId: keep.id,
      }));
    }
    unpacked.push(root === tab.root ? tab : { ...tab, root });
    for (const extra of extras) {
      unpacked.push({
        id: `layout:${extra.id}`,
        root: {
          type: "leaf",
          id: `pane:unpacked:${extra.id}`,
          views: [extra],
          activeViewId: extra.id,
        },
        focusedPaneId: `pane:unpacked:${extra.id}`,
      });
    }
  }

  // Keep non-tabbed pages (Browser, Files) to one tab.
  const seenSingleton = new Set<MistyPage>();
  const deduped = unpacked.filter((tab) => {
    const page = pageOfTab(tab);
    if (!page || pageHasTabs(page)) return true;
    if (seenSingleton.has(page)) {
      changed = true;
      return false;
    }
    seenSingleton.add(page);
    return true;
  });

  if (!changed) return layout;
  const active =
    layout.activeTabId && deduped.some((tab) => tab.id === layout.activeTabId)
      ? layout.activeTabId
      : deduped[0]?.id;
  return active ? activateTab({ ...layout, tabs: deduped }, active) : layout;
}

/** Moves the tabs of a page opened twice into the pane in front, behind what it shows. */
function joinViews(tab: WorkspaceTab, views: readonly WorkspaceView[]): WorkspaceTab {
  const open = dockTreeViews(tab.root);
  const added = views.filter(
    (view, index) =>
      !open.some((item) => item.id === view.id || item.route === view.route) &&
      views.findIndex((item) => item.route === view.route) === index,
  );
  if (!added.length) return tab;
  const shown = shownView(tab);
  const root = mapDockLeaf(tab.root, tab.focusedPaneId, (pane) => ({
    ...pane,
    views: [...pane.views, ...added],
    activeViewId: pane.activeViewId ?? shown?.id ?? added[0]!.id,
  }));
  return { ...tab, root };
}

/** Keeps each page in one place. A page with tabs takes in what a second copy of it had open. */
export function onePerPage(layout: WorkspaceLayout): WorkspaceLayout {
  const tabs = layoutTabs(layout);
  if (tabs.length < 2) return layout;
  const order = [...tabs].sort(
    (a, b) =>
      Number(b.id === layout.activeTabId) - Number(a.id === layout.activeTabId) ||
      lastFocused(b) - lastFocused(a),
  );
  const taken = new Map<MistyPage, string>();
  const joining = new Map<string, WorkspaceView[]>();
  const kept = new Set<string>();
  for (const tab of order) {
    const views = dockTreeViews(tab.root).filter((view) => !view.placeholder);
    const shown = shownView(tab);
    const page = shown && pageOfRoute(shown.route);
    const unsaved = views.some((view) => workspaceViewHasUnsavedChanges(view.id));
    if (!page) continue;
    const home = taken.get(page);
    if (home && !unsaved) {
      if (pageHasTabs(page))
        joining.set(home, [
          ...(joining.get(home) ?? []),
          ...views.filter((view) => pageOfRoute(view.route) === page),
        ]);
      continue;
    }
    if (!home) taken.set(page, tab.id);
    kept.add(tab.id);
  }
  if (!kept.size) return layout;
  const next = tabs
    .filter((tab) => kept.has(tab.id))
    .map((tab) => joinViews(tab, joining.get(tab.id) ?? []));
  if (next.length === tabs.length) return layout;
  const active =
    layout.activeTabId && kept.has(layout.activeTabId)
      ? layout.activeTabId
      : order.find((tab) => kept.has(tab.id))!.id;
  return activateTab({ ...layout, tabs: next }, active);
}
