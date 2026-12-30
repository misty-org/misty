import { beforeEach, expect, it } from "vitest";
import { dockLeaves, findDockLeaf } from "@/features/app-windows/panes/dock_tree";
import { workspaceSurfaceFromRoute } from "./route_surface";
import { useWorkspaceStore } from "./use_workspace_store";

const store = () => useWorkspaceStore.getState();
const surface = (route: string) => ({ ...workspaceSurfaceFromRoute(route)!, route });
const panes = () =>
  dockLeaves(store().layout.root).map((pane) => pane.views.map((view) => view.route));
const focused = () => findDockLeaf(store().layout.root, store().layout.focusedPaneId)!;

beforeEach(() => {
  store().reset();
  store().openDestination(surface("/build?thread=one"));
});

it("adds a tab after the open one, and shows a place that already has one", () => {
  const two = store().addTab(surface("/build?thread=two"));
  store().addTab(surface("/build?thread=three"));
  expect(panes()).toEqual([["/build?thread=one", "/build?thread=two", "/build?thread=three"]]);
  expect(store().addTab(surface("/build?thread=two")).id).toBe(two.id);
  expect(focused().activeViewId).toBe(two.id);
  expect(focused().views).toHaveLength(3);
});

it("keeps each tab's history to itself", () => {
  const two = store().addTab(surface("/build?thread=two"));
  store().updateViewRoute(two.id, "/build?thread=three");
  expect(store().navigatePane(-1)).toMatchObject({ id: two.id, route: "/build?thread=two" });
  store().focusView(focused().views[0]!.id);
  expect(store().navigatePane(-1)).toBeNull();
});

it("moves a tab along its row, splits the pane with it, and joins it back", () => {
  const first = focused();
  const two = store().addTab(surface("/build?thread=two"));
  expect(store().moveView(two.id, first.id, 0)).toBe(true);
  expect(panes()).toEqual([["/build?thread=two", "/build?thread=one"]]);
  expect(store().dockView(two.id, first.id, "right")).toBe(true);
  expect(panes()).toEqual([["/build?thread=one"], ["/build?thread=two"]]);
  expect(store().dockView(two.id, first.id, "center")).toBe(true);
  expect(panes()).toEqual([["/build?thread=one", "/build?thread=two"]]);
});

it("brings a closed pane back with every tab it had", () => {
  const first = focused();
  const two = store().addTab(surface("/build?thread=two"));
  store().dockView(two.id, first.id, "right");
  store().addTab({ ...surface("/build?thread=three"), paneId: focused().id });
  expect(store().closePane(focused().id)).toBe(true);
  expect(panes()).toEqual([["/build?thread=one"]]);
  store().reopenClosedView();
  expect(panes()).toEqual([["/build?thread=one"], ["/build?thread=two", "/build?thread=three"]]);
});

it.each([
  ["/hub?part=agents", "/hub?part=git"],
  ["/calendar", "/calendar"],
])("opens %s and %s as tabs of one page", (first, second) => {
  store().openDestination(surface(first));
  const added = store().addTab({ ...surface(second), forceNew: true });
  store().keepOnePerPage();
  expect(panes()).toEqual([[first, second]]);
  expect(focused().activeViewId).toBe(added.id);
});
