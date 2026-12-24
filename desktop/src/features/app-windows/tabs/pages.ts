import {
  activateTab,
  activeLayoutView,
  layoutTabs,
} from "@/features/app-windows/panes/layout_tabs";
import { dockTreeViews } from "@/features/app-windows/panes/dock_tree";
import { workspaceViewHasUnsavedChanges } from "@/features/app-windows/recovery/unsaved_changes";
import { desktopPageFromRoute } from "./route_surface";
import type { WorkspaceLayout, WorkspaceTab } from "./workspace_views";

export type MistyPage =
  | "work"
  | "editor"
  | "tasks"
  | "calendar"
  | "memory"
  | "hub"
  | "chats"
  | "library"
  | "browser"
  | "files";

export function pageOfRoute(route: string): MistyPage {
  const [path = "", rawQuery = ""] = route.split("#")[0]!.split("?");
  const page = desktopPageFromRoute(path);
  if (
    page === "editor" ||
    page === "calendar" ||
    page === "memory" ||
    page === "browser" ||
    page === "files"
  )
    return page;
  if (page === "agent-tasks" || /^\/spaces\/[^/]+\/tasks(?:\/|$)/.test(path)) return "tasks";
  if (page === "hub" || page === "skills") return "hub";
  const query = new URLSearchParams(rawQuery);
  if (query.get("work") === "1" || query.has("thread")) return "work";
  if (
    path === "/library" ||
    path.startsWith("/library/") ||
    /^\/spaces\/[^/]+\/(?:artifacts|docs|slides|sheets|canvas|whiteboard)(?:\/|$)/.test(path)
  )
    return "library";
  if (
    path === "/chats" ||
    path.startsWith("/chats/") ||
    /^\/spaces\/[^/]+\/(?:social|chat|voice)(?:\/|$)/.test(path)
  )
    return "chats";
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
    if (!page || (page !== "library" && taken.has(page) && !unsaved)) continue;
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
