import { allLayoutViews, dockTreeViews, layoutTabs, useWorkspaceStore } from "@app/windows";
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

/** Opens a page for an agent, or goes to it when it is open, and says where it is. */
export function openPage(route: string, newTab: boolean) {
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

  ask({ route, newTab, background: newTab });
  const views = allLayoutViews(useWorkspaceStore.getState().layout).filter((view) =>
    shows(view.route, route),
  );
  const view = views.find(({ id }) => !before.some((old) => old.id === id)) ?? views[0];
  if (!view) throw new Error(`Failed to open "${route}" in the Misty workspace.`);
  return {
    opened: route,
    focused: false,
    newTab,
    background: newTab,
    tabId: tabOf(view.id)?.id ?? null,
    viewId: view.id,
    title: view.title,
  };
}
