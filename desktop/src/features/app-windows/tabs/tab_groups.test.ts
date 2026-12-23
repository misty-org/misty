import { beforeEach, describe, expect, it } from "vitest";
import { dockLeaves, dockTreeViews } from "@/features/app-windows/panes/dock_tree";
import { layoutTabs } from "@/features/app-windows/panes/layout_tabs";
import { nextGroupColor, tidyTabGroups } from "@/features/app-windows/panes/tab_groups";
import { useWorkspaceStore } from "./use_workspace_store";
import { openPage } from "@/tests/workspace_page";

const state = () => useWorkspaceStore.getState();
const tabs = () => layoutTabs(state().layout);
const groups = () => state().layout.groups ?? [];
const tabOf = (viewId: string) =>
  tabs().find((tab) => dockTreeViews(tab.root).some((view) => view.id === viewId))!.id;
const open = (url: string) => tabOf(openPage(state(), { url }).id);
let home = "";
const order = () =>
  tabs()
    .map((tab) => tab.id)
    .filter((id) => id !== home);
const opened = () => tabs().filter((tab) => tab.id !== home);

beforeEach(() => {
  state().reset();
  home = tabs()[0]?.id ?? "";
});

describe("tab groups, as Chrome's", () => {
  it("makes a group of one tab in the first free color", () => {
    const a = open("https://a.example");
    open("https://b.example");
    state().newTabGroup(a);
    expect(groups()).toHaveLength(1);
    expect(groups()[0]).toMatchObject({ title: "", color: "grey" });
    expect(tabs().find((tab) => tab.id === a)?.group).toBe(groups()[0]!.id);
    expect(nextGroupColor(state().layout)).not.toBe("grey");
  });

  it("joins a tab dropped on another tab into a new group beside it", () => {
    const a = open("https://a.example");
    const b = open("https://b.example");
    const c = open("https://c.example");
    state().groupTabWith(c, a);
    expect(order()).toEqual([a, c, b]);
    const id = groups()[0]!.id;
    expect(
      tabs()
        .filter((tab) => tab.group === id)
        .map((tab) => tab.id),
    ).toEqual([a, c]);
  });

  it("adds a tab to the end of an existing group, and takes it out again", () => {
    const a = open("https://a.example");
    const b = open("https://b.example");
    const c = open("https://c.example");
    state().newTabGroup(a);
    const id = groups()[0]!.id;
    state().groupTabWith(c, a);
    expect(order()).toEqual([a, c, b]);
    state().addTabToGroup(b, id);
    expect(opened().every((tab) => tab.group === id)).toBe(true);
    state().removeTabFromGroup(c);
    expect(order()).toEqual([a, b, c]);
    expect(tabs().find((tab) => tab.id === c)?.group).toBeUndefined();
  });

  it("renames, recolors and folds a group, showing a tab outside it while folded", () => {
    const a = open("https://a.example");
    const b = open("https://b.example");
    state().newTabGroup(b);
    const id = groups()[0]!.id;
    state().updateTabGroup(id, { title: "Research", color: "blue" });
    expect(groups()[0]).toMatchObject({ title: "Research", color: "blue" });
    state().selectTab(b);
    const shown = state().toggleTabGroup(id);
    expect(groups()[0]!.collapsed).toBe(true);
    expect(state().layout.activeTabId).toBe(a);
    expect(shown).not.toBeNull();
    state().toggleTabGroup(id);
    expect(groups()[0]!.collapsed).toBeFalsy();
  });

  it("drags a whole group before another tab", () => {
    const a = open("https://a.example");
    const b = open("https://b.example");
    const c = open("https://c.example");
    state().newTabGroup(b);
    state().addTabToGroup(c, groups()[0]!.id);
    state().moveTabGroup(groups()[0]!.id, a);
    expect(order()).toEqual([b, c, a]);
    state().moveTabGroup(groups()[0]!.id, null);
    expect(order()).toEqual([a, b, c]);
  });

  it("moves a tab to a place and into or out of a group", () => {
    const a = open("https://a.example");
    const b = open("https://b.example");
    const c = open("https://c.example");
    state().newTabGroup(a);
    const id = groups()[0]!.id;
    state().moveTab(c, 0, id);
    expect(tabs()[0]!.id).toBe(c);
    expect(tabs()[0]!.group).toBe(id);
    state().moveTab(c, tabs().length - 1, null);
    expect(order()).toEqual([a, b, c]);
    expect(tabs().at(-1)!.group).toBeUndefined();
  });

  it("ungroups, keeping the tabs", () => {
    const a = open("https://a.example");
    open("https://b.example");
    state().newTabGroup(a);
    state().ungroupTabs(groups()[0]!.id);
    expect(groups()).toEqual([]);
    expect(opened()).toHaveLength(2);
    expect(tabs().some((tab) => tab.group)).toBe(false);
  });

  it("closes every tab in a group", () => {
    const a = open("https://a.example");
    const b = open("https://b.example");
    open("https://c.example");
    state().groupTabWith(b, a);
    expect(state().closeTabGroup(groups()[0]!.id)).toBe(true);
    expect(opened()).toHaveLength(1);
    expect(groups()).toEqual([]);
  });

  it("opens a new tab inside a group", () => {
    const a = open("https://a.example");
    state().newTabGroup(a);
    const id = groups()[0]!.id;
    const view = state().newTabInGroup(id);
    expect(tabs().find((tab) => tab.id === tabOf(view.id))?.group).toBe(id);
  });

  it("shows a group's tabs side by side in one tab, then separates them again", () => {
    const a = open("https://a.example");
    const b = open("https://b.example");
    state().groupTabWith(b, a);
    const id = groups()[0]!.id;
    state().showTabGroupSideBySide(id);
    expect(opened()).toHaveLength(1);
    expect(dockLeaves(opened()[0]!.root)).toHaveLength(2);
    state().separateTab(opened()[0]!.id);
    expect(opened()).toHaveLength(2);
    expect(opened().every((tab) => tab.group === id)).toBe(true);
  });
});

describe("tidying saved groups", () => {
  it("drops groups no tab is in, unknown groups on tabs, and odd colors", () => {
    const a = open("https://a.example");
    const b = open("https://b.example");
    const layout = {
      ...state().layout,
      tabs: tabs().map((tab) =>
        tab.id === a ? { ...tab, group: "g1" } : { ...tab, group: "gone" },
      ),
      groups: [
        { id: "g1", title: 7 as unknown as string, color: "plaid" as never },
        { id: "g2", title: "Empty", color: "red" as const },
      ],
    };
    const tidy = tidyTabGroups(layout);
    expect(tidy.groups).toEqual([{ id: "g1", title: "", color: "grey" }]);
    expect(tidy.tabs!.find((tab) => tab.id === b)?.group).toBeUndefined();
  });

  it("opens a folded group holding the open tab, and leaves a tidy layout alone", () => {
    const a = open("https://a.example");
    state().newTabGroup(a);
    const folded = {
      ...state().layout,
      activeTabId: a,
      groups: [{ ...groups()[0]!, collapsed: true }],
    };
    expect(tidyTabGroups(folded).groups?.[0]?.collapsed).toBe(false);
    const tidy = tidyTabGroups(state().layout);
    expect(tidyTabGroups(tidy)).toBe(tidy);
  });
});
