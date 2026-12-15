import {
  activeLayoutView,
  allLayoutViews,
  appendTab,
  appendTabBehind,
  mapLayoutViews,
  singleViewTab,
} from "@/features/app-windows/panes/layout_tabs";
import {
  createDockId,
  dockLeaves,
  findDockLeaf,
  mapDockLeaf,
} from "@/features/app-windows/panes/dock_tree";
import type { WorkspaceView } from "./workspace_views";
import {
  canCloseWorkspaceView,
  compareViewRecency,
  lastUsedUpdatesForView,
  nextWorkspaceFocusTimestamp,
} from "./workspace_view_operations";
import { createDefaultWorkspaceView } from "./workspace_default_view";
import type { StoreApi } from "zustand";
import type { WorkspaceStore } from "./use_workspace_store";
import { pushPaneView } from "@/features/app-windows/panes/pane_history";
import { withLayout } from "./workspace_layout_update";

export function workspaceOpenActions(
  set: StoreApi<WorkspaceStore>["setState"],
  get: () => WorkspaceStore,
): Pick<
  WorkspaceStore,
  | "openSurface"
  | "openSidebarDestination"
  | "openDestination"
  | "commitPlaceholder"
  | "addSurface"
  | "newTab"
> {
  return {
    openSurface: (request) => {
      const current = get();
      const pane =
        findDockLeaf(current.layout.root, request.paneId ?? current.layout.focusedPaneId) ??
        dockLeaves(current.layout.root)[0];
      const previous = pane.views[0];
      const replacePane =
        !request.background &&
        Boolean(previous?.placeholder || previous?.fresh) &&
        (!request.forceNew || Boolean(request.paneId));
      const existing =
        !replacePane && !request.forceNew
          ? allLayoutViews(current.layout)
              .filter((tab) => !tab.placeholder && tab.groupKey === request.groupKey)
              .sort(
                (a, b) =>
                  Number(b.route === request.route) - Number(a.route === request.route) ||
                  compareViewRecency(a, b),
              )[0]
          : undefined;
      if (existing && request.background) return existing;
      if (existing) {
        get().focusView(existing.id);
        if (request.syncExistingRoute && existing.route !== request.route)
          get().updateViewRoute(existing.id, request.route);
        return allLayoutViews(get().layout).find((tab) => tab.id === existing.id)!;
      }
      const now = nextWorkspaceFocusTimestamp(current.layout);
      const tab: WorkspaceView = {
        id: createDockId("tab"),
        surfaceId: request.surfaceId,
        groupKey: request.groupKey,
        instanceKey: createDockId("tab"),
        title: request.title,
        route: request.route,
        sidebarVisible: request.sidebarVisible ?? true,
        state: request.state ?? {},
        createdAt: now,
        lastFocusedAt: now,
      };
      const layout = replacePane
        ? {
            ...current.layout,
            focusedPaneId: pane.id,
            root: mapDockLeaf(current.layout.root, pane.id, (leaf) => ({
              ...leaf,
              views: [tab],
              activeViewId: tab.id,
              history: undefined,
            })),
          }
        : request.background
          ? appendTabBehind(current.layout, singleViewTab(tab))
          : appendTab(current.layout, singleViewTab(tab));
      set({
        ...withLayout(current, layout),
        lastUsedViewByGroup: {
          ...current.lastUsedViewByGroup,
          ...lastUsedUpdatesForView(tab, tab.id),
        },
      });
      return tab;
    },
    openSidebarDestination: (request) => {
      const current = get();
      // Explicit copies can be more recent than the original sidebar tab.
      const section =
        /^\/spaces\/[^/]+\/(ai|tasks|artifacts|agents)$|^\/home\/(friends|agents|library)$/.test(
          request.route,
        );
      const original = allLayoutViews(current.layout)
        .filter((view) => {
          if (view.placeholder) return false;
          if (!section) return view.route === request.route;
          // Preserve the selected project, folder or filter in an existing section.
          const path = view.route.split(/[?#]/)[0];
          return path === request.route || path.startsWith(request.route + "/");
        })
        .sort((a, b) => a.createdAt - b.createdAt)[0];
      if (original) {
        current.focusView(original.id);
        return original;
      }
      const active = activeLayoutView(current.layout);
      if (!active || active.placeholder || active.fresh) return current.openSurface(request);
      if (!canCloseWorkspaceView(active)) return null;
      const view: WorkspaceView = {
        ...active,
        route: request.route,
        groupKey: request.groupKey,
        surfaceId: request.surfaceId,
        title: request.title,
        state: request.state ?? {},
        lastFocusedAt: nextWorkspaceFocusTimestamp(current.layout),
      };
      const layout = {
        ...current.layout,
        root: mapDockLeaf(current.layout.root, current.layout.focusedPaneId, (pane) =>
          pushPaneView(pane, view),
        ),
      };
      set({
        ...withLayout(current, layout),
        lastUsedViewByGroup: {
          ...current.lastUsedViewByGroup,
          ...lastUsedUpdatesForView(view, view.id),
        },
      });
      return view;
    },
    openDestination: (request) => {
      const current = get();
      const active = activeLayoutView(current.layout);
      if (!active?.placeholder && !active?.fresh) {
        const spaceId = request.surfaceId === "space" ? request.groupKey.split(":")[1] : null;
        const existing = allLayoutViews(current.layout)
          .filter(
            (tab) =>
              !tab.placeholder &&
              (request.groupKey.startsWith("app:")
                ? tab.groupKey === request.groupKey
                : spaceId
                  ? tab.surfaceId === "space" && tab.groupKey.split(":")[1] === spaceId
                  : tab.groupKey === request.groupKey),
          )
          .sort(compareViewRecency)[0];
        if (existing) {
          get().focusView(existing.id);
          return existing;
        }
      }
      return get().openSurface({ ...request, syncExistingRoute: false });
    },
    commitPlaceholder: (tabId) => {
      if (
        !allLayoutViews(get().layout).some(
          (tab) => tab.id === tabId && (tab.placeholder || tab.fresh),
        )
      )
        return;
      set((current) => ({
        layout: mapLayoutViews(current.layout, (tab) =>
          tab.id === tabId ? { ...tab, placeholder: false, fresh: false } : tab,
        ),
      }));
    },
    addSurface: (request) => get().openSurface({ ...request, forceNew: true }),
    newTab: (route) => {
      const current = get(),
        idle = createDefaultWorkspaceView(),
        view = route ? { ...idle, route, placeholder: false, fresh: true } : idle;
      set(withLayout(current, appendTab(current.layout, singleViewTab(view))));
      return view;
    },
  };
}
