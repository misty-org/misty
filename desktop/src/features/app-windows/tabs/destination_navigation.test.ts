import { beforeEach, expect, it } from "vitest";
import { useWorkspaceStore } from "./use_workspace_store";
import { workspaceSurfaceFromRoute } from "./route_surface";
import { pageOfRoute } from "./pages";
import {
  activeLayoutView,
  allLayoutViews,
  layoutTabs,
} from "@/features/app-windows/panes/layout_tabs";
import { dockLeaves, findDockLeaf } from "@/features/app-windows/panes/dock_tree";
import { partialWorkspaceStore, migrateWorkspaceStore } from "./workspace_store_persistence";
import { browserWorkspaceStoreVersion } from "@/features/app-windows/recovery/workspace_recovery_storage";
import { normalizeWorkspaceLayout } from "@/features/app-windows/profiles/windows";
import { openPage } from "@/tests/workspace_page";

const store = () => useWorkspaceStore.getState();
const go = (route: string) => store().openDestination(workspaceSurfaceFromRoute(route)!);
beforeEach(() => {
  store().reset();
});

it("keeps one view for a page and goes back through what it showed", () => {
  const first = go("/spaces/family/chat");
  expect(go("/spaces/work/chat").id).toBe(first.id);
  expect(layoutTabs(store().layout)).toHaveLength(1);
  expect(store().navigatePane(-1)?.route).toBe("/spaces/family/chat");
  go("/agents");
  expect(layoutTabs(store().layout)).toHaveLength(2);
  const before = store();
  expect(go("/agents").route).toBe("/agents");
  expect(allLayoutViews(store().layout)).toEqual(allLayoutViews(before.layout));
});

it("treats a new chat tab as any other once something is typed or clicked in it", () => {
  const first = go("/spaces/family/chat");
  const fresh = store().newTab("/agents?agent=misty&new=1");
  store().commitPlaceholder(fresh.id);
  expect(go("/spaces/family/chat").id).toBe(first.id);
  expect(allLayoutViews(store().layout).some((view) => view.id === fresh.id)).toBe(true);
});

it("fills a fresh split and later restores the whole split without replacing occupied panes", () => {
  const first = go("/spaces/family/chat");
  const splitTabId = store().layout.activeTabId;
  const pane = store().splitPane(store().layout.focusedPaneId, "right")!;
  const second = go("/spaces/family/chat");
  expect(second.id).not.toBe(first.id);
  expect(store().layout.focusedPaneId).toBe(pane);
  expect(store().layout.activeTabId).toBe(splitTabId);
  go("/agents");
  expect(dockLeaves(store().layout.root)).toHaveLength(1);
  expect(go("/spaces/family/chat").id).toBe(second.id);
  expect(store().layout.activeTabId).toBe(splitTabId);
  expect(dockLeaves(store().layout.root)).toHaveLength(2);
  expect(findDockLeaf(store().layout.root, pane)?.views[0].id).toBe(second.id);
});

it("keeps Files on one page of its own", () => {
  go("/work");
  const files = go("/files");
  expect(pageOfRoute(files.route)).toBe("files");
  expect(go("/files?path=%2FUsers%2Fada").id).toBe(files.id);
  expect(layoutTabs(store().layout)).toHaveLength(2);
});

it("keeps destination reuse inside the current window", () => {
  const first = go("/spaces/family/chat");
  expect(go("/spaces/family/chat").id).toBe(first.id);
});

it("starts configured fresh tabs and stops replacing them after interaction", () => {
  const fresh = store().newTab();
  expect(fresh).toMatchObject({ surfaceId: "agents", placeholder: true });
  store().commitPlaceholder(fresh.id);
  go("/agents");
  expect(allLayoutViews(store().layout).find((view) => view.id === fresh.id)).toMatchObject({
    placeholder: false,
  });
  expect(go("/agents").id).toBe(fresh.id);
});

it("preserves established and fresh tabs across persistence", () => {
  const files = go("/agents");
  const fresh = store().newTab();
  const saved = JSON.parse(JSON.stringify(partialWorkspaceStore(store())));
  useWorkspaceStore.setState(migrateWorkspaceStore(saved, browserWorkspaceStoreVersion));
  expect(activeLayoutView(store().layout)).toMatchObject({
    id: fresh.id,
    surfaceId: "agents",
    placeholder: true,
  });
  expect(allLayoutViews(store().layout).find((view) => view.id === files.id)?.placeholder).not.toBe(
    true,
  );
});

it("recovers views hidden by old cross-app history as visible tabs", () => {
  const space = go("/spaces/family/chat");
  const files = go("/agents");
  const current = store().layout;
  const pane = dockLeaves(current.root)[0];
  const root = { ...pane, history: { entries: [space, files], index: 1 } };
  const migrated = normalizeWorkspaceLayout({
    ...current,
    root,
    tabs: [{ id: "legacy", root, focusedPaneId: pane.id }],
    activeTabId: "legacy",
  });
  expect(
    allLayoutViews(migrated)
      .map((view) => view.id)
      .sort(),
  ).toEqual([space.id, files.id].sort());
  expect(dockLeaves(migrated.root)[0].history?.entries.map((view) => view.id)).toEqual([files.id]);
  expect(normalizeWorkspaceLayout(migrated)).toEqual(migrated);
});

it("preserves an occupied split when an explicit open targets it", () => {
  const space = go("/spaces/family/chat");
  const paneId = store().layout.focusedPaneId;
  const opened = openPage(store(), { paneId, url: "https://new.example" });
  expect(opened.id).not.toBe(space.id);
  expect(allLayoutViews(store().layout).map((view) => view.id)).toEqual(
    expect.arrayContaining([space.id, opened.id]),
  );
  expect(store().layout.focusedPaneId).not.toBe(paneId);
});
