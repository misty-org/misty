import { beforeEach, expect, it } from "vitest";
import {
  addTab,
  browserStore,
  closeGroup,
  groupTab,
  moveTab,
  neighborTab,
  openBrowserFor,
  removeTab,
  reopenGroup,
  reopenTab,
  showTab,
  tabStore,
  updateGroup,
  useBrowserTabs,
  webTab,
} from "./browser_tabs";
import {
  createBrowserProfile,
  removeBrowserProfile,
} from "@/features/browser/settings/browser_profiles";
import { webAddress } from "./web_address";

const state = useBrowserTabs.getState;
const urls = () => state().tabs.map((tab) => new URL(tab.url).host);
const owner = (window = "w1") => JSON.stringify([crypto.randomUUID(), "default", window]);
const open = (host: string) => addTab(`https://${host}/`);

beforeEach(() => openBrowserFor(owner()));

it("moves a tab before another, or to the end", () => {
  const a = open("a.test");
  const b = open("b.test");
  open("c.test");
  moveTab(b, { before: a });
  expect(urls()).toEqual(["b.test", "a.test", "c.test"]);
  moveTab(b, { before: null });
  expect(urls()).toEqual(["a.test", "c.test", "b.test"]);
});

it("keeps a group together and drops it with its last tab", () => {
  const a = open("a.test");
  const b = open("b.test");
  open("c.test");
  const group = groupTab(a, "new")!;
  groupTab(b, group);
  const members = state().tabs.flatMap((tab, index) => (tab.group === group ? [index] : []));
  expect(members[1]! - members[0]!).toBe(1);
  updateGroup(group, { collapsed: true });
  showTab(a);
  expect(state().groups[0]?.collapsed).toBe(false);
  removeTab(a);
  removeTab(b);
  expect(state().groups).toEqual([]);
});

it("returns to the last used tab on close, and reopens where it was", () => {
  const a = open("a.test");
  const b = open("b.test");
  const c = open("c.test");
  showTab(a);
  showTab(b);
  removeTab(b);
  expect(state().active).toBe(a);
  expect(reopenTab()).toBe(b);
  expect(state().tabs.map((tab) => tab.id)).toEqual([a, b, c]);
  expect(neighborTab(1)).toBe(c);
});

it("adds a tab at the end, and a link beside its page", () => {
  const a = open("a.test");
  open("b.test");
  addTab("https://child.test/", { after: a, background: true });
  expect(urls()).toEqual(["a.test", "child.test", "b.test"]);
});

it("keeps a closed group to open again, and forgets a deleted one", () => {
  const a = open("a.test");
  open("b.test");
  const group = groupTab(a, "new")!;
  closeGroup(group, true);
  expect(urls()).toEqual(["b.test"]);
  reopenGroup(group);
  expect(urls()).toEqual(["b.test", "a.test"]);
  expect(state().groups[0]?.title).toBe("New group");
  closeGroup(group, false);
  expect(state().kept).toEqual([]);
});

it("never shows one person's tabs to another", () => {
  const first = owner();
  openBrowserFor(first);
  open("a.test");
  openBrowserFor(owner());
  expect(state().tabs).toEqual([]);
  openBrowserFor(first);
  expect(urls()).toEqual(["a.test"]);
});

it("tells an address from a search", () => {
  expect(webAddress("example.com/a", "google")).toBe("https://example.com/a");
  expect(webAddress("localhost:3000", "google")).toBe("http://localhost:3000/");
  expect(webAddress("what is a tab", "google")).toContain("google.com/search?q=what");
  expect(webAddress("https://me:pass@example.com", "google")).toBeNull();
});

it("resolves and inherits named browser profile stores, excluding private tabs", () => {
  const person = state().person;
  const work = createBrowserProfile(person, "Work");
  try {
    const parent = addTab("https://work.test/", { profileId: work.id });
    const child = addTab("https://auth.work.test/", { after: parent });
    const hidden = addTab("https://private.test/", { after: parent, private: true });
    const plain = addTab("https://personal.test/");

    expect(tabStore(webTab(parent))).toBe(work.dataStoreIdentifier);
    expect(webTab(child)?.profileId).toBe(work.id);
    expect(tabStore(webTab(child))).toBe(work.dataStoreIdentifier);
    expect(webTab(hidden)?.profileId).toBeUndefined();
    expect(tabStore(webTab(plain))).toBe(browserStore());
  } finally {
    removeBrowserProfile(person, work.id);
  }
  expect(tabStore(webTab(state().tabs[0]!.id))).toBe(browserStore());
});
