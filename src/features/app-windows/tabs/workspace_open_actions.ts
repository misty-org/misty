import {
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
import type {
  OpenWorkspaceSurfaceRequest,
  WorkspaceLayout,
  WorkspaceView,
} from "./workspace_views";
import { onePerPage, pageOfRoute } from "./pages";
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

function viewsOfPage(layout: WorkspaceLayout, route: string): WorkspaceView[] {
  const page = pageOfRoute(route);
  return allLayoutViews(layout)
    .filter((view) => !view.placeholder && pageOfRoute(view.route) === page)
    .sort(
      (a, b) => Number(b.route === route) - Number(a.route === route) || compareViewRecency(a, b),
    );
}

const libraryListPath = /^\/library\/?$|^\/spaces\/[^/]+\/artifacts\/?$/;

function pathOf(route: string) {
  return route.split(/[?#]/)[0] ?? "";
}

function viewsToReuse(layout: WorkspaceLayout, route: string): WorkspaceView[] {
  const views = viewsOfPage(layout, route);
  if (pageOfRoute(route) !== "library") return views;
  const list = libraryListPath.test(pathOf(route));
  return views.filter((view) =>
    list ? libraryListPath.test(pathOf(view.route)) : pathOf(view.route) === pathOf(route),
  );
}

export function workspaceOpenActions(
  set: StoreApi<WorkspaceStore>["setState"],
  get: () => WorkspaceStore,
): Pick<
  WorkspaceStore,
  | "keepOnePerPage"
  | "openSurface"
  | "openSidebarDestination"
  | "openDestination"
  | "commitPlaceholder"
  | "addSurface"
  | "newTab"
> {
  const showInPage = (open: WorkspaceView, request: OpenWorkspaceSurfaceRequest) => {
    if (open.groupKey === request.groupKey) {
      get().updateViewRoute(open.id, request.route);
      return;
    }
    const current = get();
    const view: WorkspaceView = {
      ...open,
      route: request.route,
      groupKey: request.groupKey,
      surfaceId: request.surfaceId,
      title: request.title,
      state: request.state ?? {},
      placeholder: false,
      fresh: false,
      lastFocusedAt: nextWorkspaceFocusTimestamp(current.layout),
    };
    set({
      ...withLayout(current, {
        ...current.layout,
        root: mapDockLeaf(current.layout.root, current.layout.focusedPaneId, (pane) =>
          pushPaneView(pane, view),
        ),
      }),
      lastUsedViewByGroup: {
        ...current.lastUsedViewByGroup,
        ...lastUsedUpdatesForView(view, view.id),
      },
    });
  };
  return {
    keepOnePerPage: () => {
      const current = get();
      const layout = onePerPage(current.layout);
      if (layout !== current.layout) set(withLayout(current, layout));
    },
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
      // An empty pane beside another was opened to hold what is picked next.
      const fillsSplit = replacePane && dockLeaves(current.layout.root).length > 1;
      if (!request.forceNew && !fillsSplit) {
        const [open] = viewsToReuse(current.layout, request.route);
        if (open && request.background) return open;
        if (open) {
          get().focusView(open.id);
          if (open.route !== request.route && canCloseWorkspaceView(open))
            showInPage(open, request);
          return allLayoutViews(get().layout).find((view) => view.id === open.id)!;
        }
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
      const section = /^\/spaces\/[^/]+\/(ai|tasks|artifacts|agents)$|^\/library$/.test(
        request.route,
      );
      const open = viewsOfPage(current.layout, request.route)[0];
      if (open && section) {
        // Preserve the selected project, folder or filter in an existing section.
        const path = open.route.split(/[?#]/)[0];
        if (path === request.route || path.startsWith(request.route + "/")) {
          current.focusView(open.id);
          return open;
        }
      }
      const view = current.openSurface(request);
      return view.route === request.route ? view : null;
    },
    openDestination: (request) => get().openSurface(request),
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
