import { describe, expect, it } from "vitest";
import type { FilesPlace } from "@/features/file-manager/model";
import type { PaneAPI } from "@/features/file-manager/pane_context";
import { createBrowserStore } from "./browser_store";
import { readSavedTabs, savedTabsOf, type SavedTabs } from "./saved_tabs";
import { activeSide, activeTab, createTabsStore, openTabOf, otherSide } from "./tabs_store";

const disk = (path: string): FilesPlace => ({ kind: "disk", path });

function setup(saved: SavedTabs | null = null) {
  const tabs = createTabsStore({
    start: disk("/a"),
    saved,
    makePane: (start) => ({ store: createBrowserStore(start) }) as unknown as PaneAPI,
  });
  const at = (index = 0) =>
    tabs.getState().sides[index].tabs.map((tab) => (tab.place as { path: string }).path);
  const open = () => (activeTab(tabs.getState()).place as { path: string }).path;
  return { tabs, at, open, ...tabs.getState() };
}

describe("the tabs of Files", () => {
  it("opens a tab beside the one in use, on its folder when none is named", () => {
    const { at, open, openTab, stepTab } = setup();
    openTab(disk("/b"));
    stepTab(-1);
    openTab();
    expect(at()).toEqual(["/a", "/a", "/b"]);
    openTab(disk("/c"));
    expect(at()).toEqual(["/a", "/a", "/c", "/b"]);
    expect(open()).toBe("/c");
  });

  it("follows a tab as it goes to another folder", () => {
    const { tabs, at, openTab } = setup();
    openTab(disk("/b"));
    const hidden = tabs.getState().sides[0].tabs[0];
    hidden.pane.store.getState().go(disk("/elsewhere"));
    expect(at()).toEqual(["/elsewhere", "/b"]);
  });

  it("goes to the tab before the one closed, and never closes the last", () => {
    const { tabs, at, open, openTab, closeTab } = setup();
    openTab(disk("/b"));
    openTab(disk("/c"));
    expect(closeTab()).toBe(true);
    expect(open()).toBe("/b");
    expect(closeTab(tabs.getState().sides[0].tabs[0].id)).toBe(true);
    expect(at()).toEqual(["/b"]);
    expect(closeTab()).toBe(false);
    expect(at()).toEqual(["/b"]);
  });

  it("reopens closed tabs, newest first, with their history", () => {
    const { tabs, open, openTab, closeTab, reopenTab } = setup();
    openTab(disk("/b"));
    activeTab(tabs.getState()).pane.store.getState().go(disk("/b/deep"));
    closeTab();
    openTab(disk("/c"));
    closeTab();
    reopenTab();
    expect(open()).toBe("/c");
    reopenTab();
    expect(open()).toBe("/b/deep");
    activeTab(tabs.getState()).pane.store.getState().back();
    expect(open()).toBe("/b");
    reopenTab();
    expect(tabs.getState().sides[0].tabs).toHaveLength(3);
  });

  it("keeps the ten tabs closed last", () => {
    const { tabs, openTab, closeTab } = setup();
    for (let count = 0; count < 12; count += 1) {
      openTab(disk(`/${count}`));
      closeTab();
    }
    const { closed } = tabs.getState();
    expect(closed).toHaveLength(10);
    expect(closed[0].place).toEqual(disk("/11"));
  });

  it("moves a tab to where it is dropped", () => {
    const { tabs, at, openTab, moveTab } = setup();
    openTab(disk("/b"));
    openTab(disk("/c"));
    moveTab(tabs.getState().sides[0].tabs[2].id, 0);
    expect(at()).toEqual(["/c", "/a", "/b"]);
  });

  it("opens a second pane, and closing one leaves the other and its tabs to reopen", () => {
    const { tabs, at, open, openTab, toggleSides, closeSide, switchSide, reopenTab } = setup();
    toggleSides();
    expect(tabs.getState().sides).toHaveLength(2);
    openTab(disk("/b"));
    expect([at(0), at(1)]).toEqual([["/a"], ["/a", "/b"]]);
    switchSide();
    expect(open()).toBe("/a");
    closeSide(otherSide(tabs.getState())?.id ?? "");
    expect(tabs.getState().sides).toHaveLength(1);
    expect(tabs.getState().active).toBe(activeSide(tabs.getState()).id);
    reopenTab();
    expect(open()).toBe("/b");
    closeSide(activeSide(tabs.getState()).id);
    expect(tabs.getState().sides).toHaveLength(1);
  });

  it("shows a tab a drag rests on without changing the pane in use", () => {
    const { tabs, toggleSides, openTab, switchSide, showTab } = setup();
    toggleSides();
    openTab(disk("/b"));
    switchSide();
    const before = tabs.getState().active;
    const other = otherSide(tabs.getState());
    showTab(other?.tabs[0].id ?? "", { activate: false });
    expect(tabs.getState().active).toBe(before);
    expect(openTabOf(tabs.getState().sides[1]).place).toEqual(disk("/a"));
  });

  it("comes back as it was saved", () => {
    const first = setup();
    first.openTab(disk("/b"));
    first.toggleSides();
    first.setSplit(30);
    const saved = savedTabsOf(first.tabs.getState());
    const kept = readSavedTabs(JSON.parse(JSON.stringify(saved)));
    const second = setup(kept);
    expect(savedTabsOf(second.tabs.getState())).toEqual(saved);
    expect(second.open()).toBe("/b");
  });
});

describe("what was saved", () => {
  it("reads every kind of place, and only its own parts", () => {
    const places: FilesPlace[] = [
      disk("/a"),
      { kind: "recent" },
      { kind: "map" },
      { kind: "album", id: "1", name: "Trip" },
      { kind: "tag", name: "Red", color: 6 },
      { kind: "source", source: "s", name: "Cloud", path: "a/b", writable: true },
    ];
    const extra = places.map((place) => ({ ...place, secret: "x" }));
    const read = readSavedTabs({ sides: [{ places: extra, open: 2 }], active: 0, split: 40 });
    expect(read).toEqual({ sides: [{ places, open: 2 }], active: 0, split: 40 });
  });

  it("leaves out what it can't read", () => {
    for (const bad of [null, 3, "x", {}, { sides: 1 }, { sides: [] }, { sides: [null] }])
      expect(readSavedTabs(bad)).toBeNull();
    expect(
      readSavedTabs({
        sides: [
          { places: [{ kind: "disk" }, { kind: "nowhere" }, disk("/a")], open: 9 },
          { places: [{ kind: "tag", name: "Red" }] },
          { places: [disk("/third")] },
        ],
        active: 4,
        split: 900,
      }),
    ).toEqual({ sides: [{ places: [disk("/a")], open: 0 }], active: 0, split: 50 });
  });
});
