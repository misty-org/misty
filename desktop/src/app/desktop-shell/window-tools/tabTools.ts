import { useSearchDialog } from "@app/shell/searchStore";
import {
  activeLayoutView,
  closedItemViews,
  dockLeaves,
  isEmptyTab,
  layoutTabs,
  maxWorkspacePanes,
  openRouteInNewWindow,
  pageOfRoute,
  pageOfTab,
  paneViewLabel,
  sameTabStrip,
  spacesSnapshot,
  splitKeepsGrid,
  tabLabel,
  useWorkspaceStore,
  windowSpace,
  workspaceSurfaceFromRoute,
  workspaceViewHasUnsavedChanges,
  type DockSplitDirection,
  type MistyPage,
  type WorkspaceDockNode,
  type WorkspaceTab,
} from "@app/windows";
import { buildThreadRouteId, getBuildThread } from "@features/build/buildThreads";
import { openSettings } from "@features/settings";
import { text, threadInFront, threadOf } from "./askedChat";
import { openBehind, openPage, routeOfPage } from "./openPage";
import { toolkitNow, webpagesInFront } from "./toolkitTools";
import { openWindows } from "./windowsTools";
import type { Here, WindowTools } from "./windowTools";

const store = () => useWorkspaceStore.getState();

/** Two pages go by another name inside Misty than the one agents use. */
const pageName = (page: MistyPage) =>
  page === "work" ? "build" : page === "chats" ? "social" : page;

/** The address follows the tab in front. */
const followTab = () => window.dispatchEvent(new Event("misty:workspace-projection-applied"));

const openTabs = () => layoutTabs(store().layout).filter((tab) => !isEmptyTab(tab));
const inFront = () => {
  const { layout } = store();
  return layout.activeTabId ?? layoutTabs(layout)[0]!.id;
};

function tabAt(value: unknown): WorkspaceTab {
  const id = text(value);
  const tab = openTabs().find((item) => item.id === id);
  if (!tab) throw new Error(`No tab "${id}" is open. Ask tabs_list again.`);
  return tab;
}

function paneAt(value: unknown) {
  const id = text(value);
  for (const tab of layoutTabs(store().layout)) {
    const pane = dockLeaves(tab.root).find((leaf) => leaf.id === id);
    if (pane) return { tab, pane };
  }
  throw new Error(`No pane "${id}" is open. Ask tabs_list again.`);
}

const splitsOf = (
  node: WorkspaceDockNode,
): { splitId: string; direction: string; ratio: number }[] =>
  node.type === "leaf"
    ? []
    : [
        { splitId: node.id, direction: node.direction, ratio: node.ratio },
        ...splitsOf(node.first),
        ...splitsOf(node.second),
      ];

function describeTab(tab: WorkspaceTab) {
  const page = pageOfTab(tab);
  const splits = splitsOf(tab.root);
  return {
    tabId: tab.id,
    title: tabLabel(tab),
    page: page && pageName(page),
    inFront: tab.id === inFront(),
    panes: dockLeaves(tab.root).map((pane) => {
      const view = pane.views.find(({ id }) => id === pane.activeViewId) ?? pane.views[0];
      return {
        paneId: pane.id,
        title: paneViewLabel(view),
        route: view && !view.placeholder ? view.route : null,
        focused: pane.id === tab.focusedPaneId,
      };
    }),
    ...(splits.length ? { splits } : {}),
  };
}

/** Where a view is now. */
function placeOf(viewId: string) {
  for (const tab of layoutTabs(store().layout))
    for (const pane of dockLeaves(tab.root)) {
      const view = pane.views.find(({ id }) => id === viewId);
      if (view)
        return {
          tabId: tab.id,
          paneId: pane.id,
          title: paneViewLabel(view),
          route: view.route,
          inFront: tab.id === inFront(),
        };
    }
  throw new Error("The tab closed meanwhile.");
}

/**
 * Moves tabs about, and gives the owner back the tab and pane they had in front unless `show`. Most ways to move a
 * tab bring it to the front, since a person moves one to look at it.
 */
function keepPlace<T>(show: boolean, work: () => T): T {
  const tabId = inFront();
  const paneId = store().layout.focusedPaneId;
  try {
    return work();
  } finally {
    if (!show) {
      if (inFront() !== tabId) store().selectTab(tabId);
      store().focusPane(paneId);
    }
    followTab();
  }
}

/** The address a call asks for, checked. */
export function routeOf(input: Record<string, unknown>, here: Here): string {
  const named = text(input.route);
  const page = text(input.page);
  if (!named && !page) throw new Error("Say what to open: a page, or a route from tabs_list.");
  if (named && page) throw new Error("Give a page or a route, not both.");
  if (page === "settings")
    throw new Error("Settings opens over Misty and has no tab. Use app_navigate with settings.");
  if (!named) return routeOfPage(page, here.spaceId);
  if (!named.startsWith("/"))
    throw new Error("A route is an address inside Misty. Web addresses open with browser_open.");
  const threadId = buildThreadRouteId(named);
  if (threadId && !getBuildThread(here.buildScope, threadId))
    throw new Error(`Build has no thread "${threadId}". Get IDs with build_list_threads.`);
  if (!workspaceSurfaceFromRoute(named))
    throw new Error(`"${named}" is not an address of a page in Misty.`);
  return named;
}

function mustBeSaved(views: readonly { id: string }[]) {
  if (views.some(({ id }) => workspaceViewHasUnsavedChanges(id)))
    throw new Error(
      "It has changes that aren't saved yet. Its owner saves or discards them first.",
    );
}

const side = (value: unknown) => (text(value) || "right") as DockSplitDirection;

/** Whether the pane has room beside it, said before anything moves. */
function mustSplit(tab: WorkspaceTab, paneId: string, direction: DockSplitDirection) {
  if (dockLeaves(tab.root).length >= maxWorkspacePanes)
    throw new Error(
      `A tab holds ${maxWorkspacePanes} panes, and this one is full. Use another tab.`,
    );
  if (!splitKeepsGrid(tab.root, paneId, direction))
    throw new Error("That pane can't be split to that side. Try another direction or pane.");
}

/** Puts an open view in a pane. What the pane showed takes the view's place. */
function putIn(viewId: string, paneId: string, show: boolean) {
  const { pane } = paneAt(paneId);
  if (pane.views.some(({ id }) => id === viewId)) return;
  const moved = keepPlace(show, () => store().dockView(viewId, paneId, "center"));
  if (!moved) throw new Error("It is open in a tab, but couldn't be put in that pane.");
}

const viewOf = (tab: WorkspaceTab) => {
  const view = activeLayoutView(tab);
  if (!view || view.placeholder) throw new Error("That tab is empty, so there is nothing to move.");
  return view;
};

export const tabTools = {
  "app.where": async (_input, here) => {
    const { layout } = store();
    const tab = openTabs().find(({ id }) => id === inFront());
    const view = activeLayoutView(layout);
    const shown = view && !view.placeholder ? view : null;
    const thread = threadInFront(here.buildScope);
    const asking = thread && (await threadOf({}, here).catch(() => undefined));
    const space = windowSpace(spacesSnapshot().spaces);
    return {
      misty: document.hasFocus() ? "in front" : "behind another app or window",
      space: space ? { spaceId: space.id, name: space.name } : null,
      page: shown && pageName(pageOfRoute(shown.route)),
      tab: tab && {
        tabId: tab.id,
        title: tabLabel(tab),
        route: shown?.route ?? null,
        paneId: layout.focusedPaneId,
      },
      chat: thread
        ? {
            threadId: thread.id,
            title: thread.title,
            folder: thread.checkoutPath,
            isThisChat: asking?.id === thread.id,
          }
        : null,
      toolkit: thread ? toolkitNow() : null,
      webpages: webpagesInFront(thread),
      searchOpen: useSearchDialog.getState().open,
      windows: await openWindows(),
    };
  },

  "tabs.list": ({ page }) => {
    const tabs = openTabs()
      .map(describeTab)
      .filter((tab) => !page || tab.page === page);
    const closed = store().closedItems.map((item, index) => ({
      index,
      titles: closedItemViews(item).map(paneViewLabel),
    }));
    return { tabs, closed };
  },

  "tabs.open": (input, here) => {
    const show = input.show === true;
    if (text(input.page) === "settings" && !text(input.route)) {
      if (!show)
        throw new Error(
          "Settings opens over Misty, so it only opens in front. Ask with show true.",
        );
      openSettings();
      return { opened: "settings", inFront: true };
    }
    const route = routeOf(input, here);
    const paneId = text(input.paneId);
    if (paneId) paneAt(paneId);
    const viewId = show ? openPage(route, true, false).viewId : openBehind(route);
    if (paneId) putIn(viewId, paneId, show);
    return placeOf(viewId);
  },

  "tabs.show": ({ tabId }) => {
    const tab = tabAt(tabId);
    store().selectTab(tab.id);
    followTab();
    return describeTab(tabAt(tab.id));
  },

  "tabs.close": ({ tabId }) => {
    const tab = tabAt(tabId);
    mustBeSaved(dockLeaves(tab.root).flatMap(({ views }) => views));
    if (!store().closeTab(tab.id)) throw new Error("That tab can't be closed now.");
    followTab();
    return { closed: tabLabel(tab) };
  },

  "tabs.reopen": ({ index, show }) => {
    const at = typeof index === "number" ? index : 0;
    if (!store().closedItems[at])
      throw new Error("Nothing was closed there. `closed` of tabs_list says what can come back.");
    const view = keepPlace(show === true, () => store().reopenClosedView(at));
    if (!view) throw new Error("That tab can't be opened again.");
    return placeOf(view.id);
  },

  "tabs.move": async (input) => {
    const tab = tabAt(input.tabId);
    const show = input.show === true;
    switch (input.to) {
      case "position": {
        if (typeof input.index !== "number") throw new Error("Say which place with index.");
        const page = pageOfTab(tab);
        const row = openTabs().filter((item) => sameTabStrip(pageOfTab(item), page));
        store().moveTab(
          tab.id,
          input.index,
          row.map(({ id }) => id),
        );
        return describeTab(tabAt(tab.id));
      }
      case "apart": {
        const views = dockLeaves(tab.root).flatMap((pane) => pane.activeViewId ?? []);
        if (!store().separateTabSplits(tab.id))
          throw new Error("That tab has one pane, so there is nothing to take apart.");
        followTab();
        return { tabs: views.map(placeOf) };
      }
      case "window": {
        if (!show)
          throw new Error("A new window comes in front of the owner. Ask with show true for that.");
        const view = viewOf(tab);
        mustBeSaved([view]);
        await openRouteInNewWindow(view.route);
        store().closeView(view.id);
        followTab();
        return { movedToNewWindow: view.route };
      }
    }
    const view = viewOf(tab);
    if (!text(input.paneId)) throw new Error("Say which pane with paneId, from tabs_list.");
    const target = paneAt(input.paneId);
    if (input.to === "pane") {
      putIn(view.id, target.pane.id, show);
      return placeOf(view.id);
    }
    const direction = side(input.direction);
    mustSplit(target.tab, target.pane.id, direction);
    if (!keepPlace(show, () => store().dockView(view.id, target.pane.id, direction)))
      throw new Error("That is the same pane. Name another one.");
    return placeOf(view.id);
  },

  "panes.split": (input, here) => {
    const { tab, pane } = paneAt(input.paneId);
    const direction = side(input.direction);
    mustSplit(tab, pane.id, direction);
    if (!text(input.page) && !text(input.route)) {
      const paneId = keepPlace(false, () => {
        store().selectTab(tab.id);
        return store().splitPane(pane.id, direction);
      });
      if (!paneId) throw new Error("That pane can't be split.");
      return { tabId: tab.id, paneId, empty: true };
    }
    const viewId = openBehind(routeOf(input, here));
    if (!keepPlace(false, () => store().dockView(viewId, pane.id, direction)))
      throw new Error("That is what the pane shows already. Name another page or pane.");
    return placeOf(viewId);
  },

  "panes.focus": ({ paneId }) => {
    const { tab, pane } = paneAt(paneId);
    if (inFront() !== tab.id) store().selectTab(tab.id);
    store().focusPane(pane.id);
    followTab();
    return describeTab(tabAt(tab.id));
  },

  "panes.resize": ({ splitId, ratio }) => {
    const id = text(splitId);
    const tab = openTabs().find(({ root }) => splitsOf(root).some((split) => split.splitId === id));
    if (!tab) throw new Error(`No split "${id}" is open. Ask tabs_list again.`);
    keepPlace(false, () => {
      store().selectTab(tab.id);
      store().updateSplitRatio(id, Number(ratio));
    });
    return describeTab(tabAt(tab.id));
  },

  "panes.close": ({ paneId }) => {
    const { tab, pane } = paneAt(paneId);
    if (dockLeaves(tab.root).length < 2)
      throw new Error("That is the only pane of its tab. Close the tab with tabs_close.");
    mustBeSaved(pane.views);
    const closed = keepPlace(false, () => {
      store().selectTab(tab.id);
      return store().closePane(pane.id);
    });
    if (!closed) throw new Error("That pane can't be closed now.");
    return describeTab(tabAt(tab.id));
  },
} satisfies WindowTools;
