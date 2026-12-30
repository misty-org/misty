import { beforeEach, describe, expect, it } from "vitest";
import { dockLeaves, dockTreeViews } from "./dock_tree";
import { activeLayoutView, allLayoutViews, layoutTabs } from "./layout_tabs";
import { useWorkspaceStore } from "@/features/app-windows/tabs/use_workspace_store";
import {
  migrateWorkspaceStore,
  partialWorkspaceStore,
} from "@/features/app-windows/tabs/workspace_store_persistence";
import { browserWorkspaceStoreVersion } from "@/features/app-windows/recovery/workspace_recovery_storage";
import { openPage } from "@/tests/workspace_page";

const state = () => useWorkspaceStore.getState();
const browser = (url: string) => openPage(state(), { url });
const owner = (viewId: string) =>
  layoutTabs(state().layout).find((tab) =>
    dockTreeViews(tab.root).some((view) => view.id === viewId),
  )!;

const named = (id: string, title: string) =>
  useWorkspaceStore.setState(({ layout }) => ({
    layout: {
      ...layout,
      tabs: layoutTabs(layout).map((tab) => (tab.id === id ? { ...tab, title } : tab)),
    },
  }));

beforeEach(() => {
  state().reset();
});

describe("window → tabs → panes", () => {
  it("opens apps in separate tabs and keeps one view per pane", () => {
    const first = browser("https://one.example");
    const second = browser("https://two.example");
    expect(owner(first.id).id).not.toBe(owner(second.id).id);
    expect(activeLayoutView(state().layout)?.id).toBe(second.id);
    expect(
      layoutTabs(state().layout).every((tab) =>
        dockLeaves(tab.root).every((pane) => pane.views.length === 1),
      ),
    ).toBe(true);
  });

  it("switches entire split arrangements and restores focus, sizes, and background state", () => {
    const first = browser("https://one.example");
    const firstTab = owner(first.id).id;
    const pane = state().splitPane(state().layout.focusedPaneId, "right")!;
    const beside = openPage(state(), { url: "https://beside.example", paneId: pane });
    const root = state().layout.root;
    if (root.type !== "split") throw new Error("Expected split");
    state().updateSplitRatio(root.id, 0.63);
    const second = browser("https://two.example");
    expect(dockLeaves(state().layout.root)).toHaveLength(1);
    state().renameView(beside.id, "Background title");
    state().selectTab(firstTab);
    expect(dockLeaves(state().layout.root)).toHaveLength(2);
    expect(state().layout.root).toMatchObject({ id: root.id, ratio: 0.63 });
    expect(state().layout.focusedPaneId).toBe(pane);
    expect(activeLayoutView(state().layout)?.title).toBe("Background title");
    expect(allLayoutViews(state().layout).some((view) => view.id === second.id)).toBe(true);
  });

  it("closes and reopens a complete tab with all panes and its custom name", () => {
    const first = browser("https://one.example"),
      id = owner(first.id).id;
    const pane = state().splitPane(state().layout.focusedPaneId, "down")!;
    const second = openPage(state(), { url: "https://two.example", paneId: pane });
    named(id, "Research");
    const saved = owner(first.id);
    expect(state().closeTab(id)).toBe(true);
    expect(
      allLayoutViews(state().layout).some((view) => view.id === first.id || view.id === second.id),
    ).toBe(false);
    state().reopenClosedView();
    expect(owner(first.id)).toMatchObject(saved);
    expect(state().layout.activeTabId).toBe(id);
  });

  it("closes a pane without hiding its contents in another pane and can reopen it", () => {
    const first = browser("https://one.example");
    const pane = state().splitPane(state().layout.focusedPaneId, "right")!;
    const second = openPage(state(), { url: "https://two.example", paneId: pane });
    state().closePane(pane);
    expect(dockTreeViews(state().layout.root).map((view) => view.id)).toEqual([first.id]);
    state().reopenClosedView();
    expect(dockLeaves(state().layout.root)).toHaveLength(2);
    expect(dockTreeViews(state().layout.root).map((view) => view.id)).toEqual([
      first.id,
      second.id,
    ]);
  });

  it("moves a view from another tab into a split and removes its empty source tab", () => {
    const first = browser("https://one.example"),
      second = browser("https://two.example");
    const sourceId = owner(second.id).id;
    state().focusView(first.id);
    expect(state().dockView(second.id, state().layout.focusedPaneId, "right")).toBe(true);
    expect(dockTreeViews(state().layout.root).map((view) => view.id)).toEqual([
      first.id,
      second.id,
    ]);
    expect(layoutTabs(state().layout).some((tab) => tab.id === sourceId)).toBe(false);
  });

  it("exchanges two different pages on a center drop rather than mixing their tabs", () => {
    const first = browser("https://one.example");
    const pane = state().splitPane(state().layout.focusedPaneId, "right")!;
    const second = state().addSurface({
      surfaceId: "chats",
      groupKey: "tool:chats",
      title: "Chats",
      route: "/chats",
      paneId: pane,
    });
    expect(state().dockView(first.id, pane, "center")).toBe(true);
    expect(dockTreeViews(state().layout.root).map((view) => view.id)).toEqual([
      second.id,
      first.id,
    ]);
    expect(dockLeaves(state().layout.root).every((pane) => pane.views.length === 1)).toBe(true);
  });

  it("round-trips all layouts, selected tabs, and custom labels through persistence and snapshots", () => {
    const first = browser("https://one.example"),
      id = owner(first.id).id;
    state().splitPane(state().layout.focusedPaneId, "right");
    named(id, "Research");
    browser("https://two.example");
    const persisted = JSON.parse(JSON.stringify(partialWorkspaceStore(state())));
    const expectedIds = allLayoutViews(state().layout).map((view) => view.id);
    state().reset();
    useWorkspaceStore.setState(migrateWorkspaceStore(persisted, browserWorkspaceStoreVersion));
    expect(allLayoutViews(state().layout).map((view) => view.id)).toEqual(expectedIds);
    state().selectTab(id);
    expect(dockLeaves(state().layout.root)).toHaveLength(2);
    expect(owner(first.id).title).toBe("Research");
  });
});

it("opens replaceable Agents in new tabs and splits and navigates inside the selected split", () => {
  expect(state().newTab()).toMatchObject({
    route: "/build",
    surfaceId: "work",
    placeholder: true,
  });
  const tabId = state().layout.activeTabId;
  const paneId = state().splitPane(state().layout.focusedPaneId, "right")!;
  expect(activeLayoutView(state().layout)).toMatchObject({
    route: "/build",
    surfaceId: "work",
    placeholder: true,
  });
  const view = openPage(state(), { url: "https://example.com", paneId });
  expect(state().layout.activeTabId).toBe(tabId);
  expect(dockTreeViews(state().layout.root)).toHaveLength(2);
  expect(activeLayoutView(state().layout)?.id).toBe(view.id);
});

it("restores a closed pane's own history and split proportions", () => {
  state().newTab();
  const paneId = state().splitPane(state().layout.focusedPaneId, "right")!;
  const one = state().openSurface({
    surfaceId: "work",
    groupKey: "app:workbench",
    title: "Files",
    route: "/build",
    paneId,
  });
  state().updateViewRoute(one.id, "/files?path=Downloads");
  state().closePane(paneId);
  state().reopenClosedView();
  expect(state().layout.focusedPaneId).toBe(paneId);
  expect(activeLayoutView(state().layout)?.route).toBe("/files?path=Downloads");
  expect(state().navigatePane(-1)).toMatchObject({ id: one.id, route: "/build" });
});
