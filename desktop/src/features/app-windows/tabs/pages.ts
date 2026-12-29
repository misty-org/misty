import {
  activateTab,
  activeLayoutView,
  layoutTabs,
} from "@/features/app-windows/panes/layout_tabs";
import { dockTreeViews } from "@/features/app-windows/panes/dock_tree";
import { workspaceViewHasUnsavedChanges } from "@/features/app-windows/recovery/unsaved_changes";
import { desktopPageFromRoute, isLibraryPath } from "./route_surface";
import type { WorkspaceLayout, WorkspaceTab } from "./workspace_views";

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

function lastFocused(tab: WorkspaceTab) {
  return Math.max(0, ...dockTreeViews(tab.root).map((view) => view.lastFocusedAt));
}

export function onePerPage(layout: WorkspaceLayout): WorkspaceLayout {
  const tabs = layoutTabs(layout);
  if (tabs.length < 2 && !layout.groups?.length) return layout;
  const order = [...tabs].sort(
    (a, b) =>
      Number(b.id === layout.activeTabId) - Number(a.id === layout.activeTabId) ||
      lastFocused(b) - lastFocused(a),
  );
  const taken = new Set<MistyPage>();
  const kept = new Set<string>();
  for (const tab of order) {
    const views = dockTreeViews(tab.root).filter((view) => !view.placeholder);
    const active = activeLayoutView(tab);
    const shown = active && !active.placeholder ? active : views[0];
    const page = shown && pageOfRoute(shown.route);
    const unsaved = views.some((view) => workspaceViewHasUnsavedChanges(view.id));
    if (!page || (taken.has(page) && !unsaved)) continue;
    taken.add(page);
    kept.add(tab.id);
  }
  if (!kept.size) return layout;
  const next = tabs.filter((tab) => kept.has(tab.id));
  if (next.length === tabs.length && !layout.groups?.length && tabs.every((tab) => !tab.group))
    return layout;
  const active =
    layout.activeTabId && kept.has(layout.activeTabId)
      ? layout.activeTabId
      : order.find((tab) => kept.has(tab.id))!.id;
  return activateTab(
    { ...layout, groups: undefined, tabs: next.map((tab) => ({ ...tab, group: undefined })) },
    active,
  );
}
