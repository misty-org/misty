import { beforeEach, expect, it } from "vitest";
import { dockLeaves, findDockLeaf } from "@/features/app-windows/panes/dockTree";
import { layoutTabs } from "@/features/app-windows/panes/layoutTabs";
import { workspaceSurfaceFromRoute } from "./routeSurface";
import { useWorkspaceStore } from "./useWorkspaceStore";

const store = () => useWorkspaceStore.getState();
const surface = (route: string) => ({ ...workspaceSurfaceFromRoute(route)!, route });
/** The row of tabs, and the panes each one holds. */
const tabs = () =>
  layoutTabs(store().layout).map((tab) =>
    dockLeaves(tab.root).map((pane) => pane.views.map((view) => view.route).join()),
  );
const focused = () => findDockLeaf(store().layout.root, store().layout.focusedPaneId)!;

beforeEach(() => {
  store().reset();
  store().openDestination(surface("/build?thread=one"));
});

it("adds a tab after the open one, and shows a place that already has one", () => {
  const one = focused().views[0]!.id;
  const two = store().addTab(surface("/build?thread=two"));
  store().focusView(one);
  store().addTab(surface("/build?thread=three"));
  expect(tabs()).toEqual([["/build?thread=one"], ["/build?thread=three"], ["/build?thread=two"]]);
  expect(store().addTab(surface("/build?thread=two")).id).toBe(two.id);
  expect(focused().activeViewId).toBe(two.id);
  expect(tabs()).toHaveLength(3);
});

it("keeps each tab's history to itself", () => {
  const two = store().addTab(surface("/build?thread=two"));
  store().updateViewRoute(two.id, "/build?thread=three");
  expect(store().navigatePane(-1)).toMatchObject({ id: two.id, route: "/build?thread=two" });
  store().selectTab(layoutTabs(store().layout)[0]!.id);
  expect(store().navigatePane(-1)).toBeNull();
});

it("moves a tab along the row, puts it beside another, and gives each its own tab again", () => {
  const first = focused();
  const two = store().addTab(surface("/build?thread=two"));
  expect(store().moveTab(store().layout.activeTabId!, 0)).toBe(true);
  expect(tabs()).toEqual([["/build?thread=two"], ["/build?thread=one"]]);
  expect(store().dockView(two.id, first.id, "right")).toBe(true);
  expect(tabs()).toEqual([["/build?thread=one", "/build?thread=two"]]);
  expect(store().separateTabSplits(store().layout.activeTabId!)).toBe(true);
  expect(tabs()).toEqual([["/build?thread=one"], ["/build?thread=two"]]);
});

it("swaps two panes when one is dropped on the other, so a pane never holds tabs", () => {
  const first = focused();
  const two = store().addTab(surface("/build?thread=two"));
  store().dockView(two.id, first.id, "right");
  expect(store().moveView(two.id, first.id)).toBe(true);
  expect(tabs()).toEqual([["/build?thread=two", "/build?thread=one"]]);
});

it("brings a closed pane back beside the one it was with", () => {
  const first = focused();
  const two = store().addTab(surface("/build?thread=two"));
  store().dockView(two.id, first.id, "right");
  expect(store().closePane(focused().id)).toBe(true);
  expect(tabs()).toEqual([["/build?thread=one"]]);
  store().reopenClosedView();
  expect(tabs()).toEqual([["/build?thread=one", "/build?thread=two"]]);
});

it.each([
  ["/hub?part=agents", "/hub?part=git"],
  ["/calendar", "/calendar"],
])("opens %s and %s as tabs of one page", (first, second) => {
  store().openDestination(surface(first));
  const added = store().addTab({ ...surface(second), forceNew: true });
  store().unpackPaneViews();
  expect(tabs().slice(-2)).toEqual([[first], [second]]);
  expect(focused().activeViewId).toBe(added.id);
});
