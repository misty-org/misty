import {
  activateTab,
  allLayoutViews,
  appendTab,
  appendTabBehind,
  isEmptyTab,
  layoutTabs,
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
  WorkspacePane,
  WorkspaceView,
} from "./workspace_views";
import {
  onePerPage,
  pageHasTabs,
  pageOfRoute,
  pageOfTab,
  unpackNestedPaneViews,
  type MistyPage,
} from "./pages";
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

const activeViewOf = (pane: WorkspacePane): WorkspaceView | undefined =>
  pane.views.find((view) => view.id === pane.activeViewId) ?? pane.views[0];

/** Where a new tab of a page goes: the asked pane, the one in front, or the page's last used one. */
function paneOfPage(layout: WorkspaceLayout, page: MistyPage, paneId?: string) {
  const places = layoutTabs(layout).flatMap((tab) =>
    dockLeaves(tab.root).flatMap((pane) => {
      const view = activeViewOf(pane);
      return view && (view.placeholder ? pane.id === paneId : pageOfRoute(view.route) === page)
        ? [{ tab, pane, view }]
        : [];
    }),
  );
  return (
    places.find(({ pane }) => pane.id === paneId) ??
    places.find(({ pane }) => pane.id === layout.focusedPaneId) ??
    places.sort((a, b) => compareViewRecency(a.view, b.view))[0]
  );
}

function viewFor(request: OpenWorkspaceSurfaceRequest, now: number): WorkspaceView {
  return {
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
}

export function workspaceOpenActions(
  set: StoreApi<WorkspaceStore>["setState"],
  get: () => WorkspaceStore,
): Pick<
  WorkspaceStore,
  | "keepOnePerPage"
  | "unpackPaneViews"
  | "openSurface"
  | "openSidebarDestination"
  | "openDestination"
  | "commitPlaceholder"
  | "addSurface"
  | "addTab"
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
    unpackPaneViews: () => {
      const current = get();
      const layout = unpackNestedPaneViews(current.layout);
      if (layout !== current.layout) set(withLayout(current, layout));
    },
    openSurface: (request) => {
      const current = get();
      const pane =
        findDockLeaf(current.layout.root, request.paneId ?? current.layout.focusedPaneId) ??
        dockLeaves(current.layout.root)[0];
      const previous = activeViewOf(pane);
      // Another page never takes the place of one tab among several.
      const mayReplace =
        pane.views.length < 2 ||
        (previous && pageOfRoute(previous.route) === pageOfRoute(request.route));
      const replacePane =
        !request.background &&
        mayReplace &&
        Boolean(previous?.placeholder || previous?.fresh) &&
        (!request.forceNew || Boolean(request.paneId));
      // An empty pane beside another was opened to hold what is picked next.
      const fillsSplit = replacePane && dockLeaves(current.layout.root).length > 1;
      if (!request.forceNew && !fillsSplit) {
        const [open] = viewsOfPage(current.layout, request.route);
        if (open && request.background)
          return open.route === request.route || !pageHasTabs(pageOfRoute(request.route))
            ? open
            : get().addTab(request);
        if (open) {
          get().focusView(open.id);
          if (open.route !== request.route && canCloseWorkspaceView(open))
            showInPage(open, request);
          return allLayoutViews(get().layout).find((view) => view.id === open.id)!;
        }
      }
      const now = nextWorkspaceFocusTimestamp(current.layout);
      const tab = viewFor(request, now);
      const layout = replacePane
        ? {
            ...current.layout,
            focusedPaneId: pane.id,
            root: mapDockLeaf(current.layout.root, pane.id, (leaf) => ({
              ...leaf,
              views: previous
                ? leaf.views.map((view) => (view.id === previous.id ? tab : view))
                : [tab],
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
    addTab: (request) => {
      const page = pageOfRoute(request.route);
      if (!pageHasTabs(page)) return get().openSurface(request);
      const open = viewsOfPage(get().layout, request.route)[0];
      if (!request.forceNew && open?.route === request.route) {
        if (!request.background) get().focusView(open.id);
        return open;
      }
      const current = get();
      const { background } = request;
      const now = nextWorkspaceFocusTimestamp(current.layout);
      const added = { ...viewFor(request, now), ...(background ? { lastFocusedAt: 0 } : {}) };
      const existingTabs = layoutTabs(current.layout);
      // If the focused pane is a lone placeholder, replace it instead of leaving an empty tab behind.
      const place = paneOfPage(current.layout, page, request.paneId);
      if (place && place.view.placeholder && dockLeaves(place.tab.root).length === 1) {
        const root = mapDockLeaf(place.tab.root, place.pane.id, (pane) => ({
          ...pane,
          views: [added],
          activeViewId: added.id,
        }));
        const tabs = existingTabs.map((tab) =>
          tab.id === place.tab.id ? { ...tab, root, focusedPaneId: place.pane.id } : tab,
        );
        const shown = background ? (current.layout.activeTabId ?? place.tab.id) : place.tab.id;
        set({
          ...withLayout(current, activateTab({ ...current.layout, tabs }, shown)),
          ...(background
            ? {}
            : {
                lastUsedViewByGroup: {
                  ...current.lastUsedViewByGroup,
                  ...lastUsedUpdatesForView(added, added.id),
                },
              }),
        });
        return added;
      }

      // Open as a new top-level tab right after the active tab of the same page (or at the end).
      const created = singleViewTab(added);
      const baseTabs = background ? existingTabs : existingTabs.filter((tab) => !isEmptyTab(tab));
      const activeIndex = baseTabs.findIndex(
        (tab) => tab.id === current.layout.activeTabId && pageOfTab(tab) === page,
      );
      let insertAt = baseTabs.length;
      if (activeIndex >= 0) {
        insertAt = activeIndex + 1;
      } else {
        const lastSamePage = baseTabs.findLastIndex((tab) => pageOfTab(tab) === page);
        if (lastSamePage >= 0) insertAt = lastSamePage + 1;
      }
      const tabs = [...baseTabs];
      tabs.splice(insertAt, 0, created);
      const shown = background ? (current.layout.activeTabId ?? created.id) : created.id;
      set({
        ...withLayout(current, activateTab({ ...current.layout, tabs }, shown)),
        ...(background
          ? {}
          : {
              lastUsedViewByGroup: {
                ...current.lastUsedViewByGroup,
                ...lastUsedUpdatesForView(added, added.id),
              },
            }),
      });
      return added;
    },
    newTab: (route) => {
      const current = get(),
        idle = createDefaultWorkspaceView(),
        view = route ? { ...idle, route, placeholder: false, fresh: true } : idle;
      set(withLayout(current, appendTab(current.layout, singleViewTab(view))));
      return view;
    },
  };
}
