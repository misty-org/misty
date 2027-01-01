import { beforeEach, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  newWindow: vi.fn(async () => undefined),
  openSettings: vi.fn(),
}));
vi.mock("@features/build/buildThreads", () => ({
  buildThreadRouteId: (route: string) => /^\/build\?thread=(.+)$/.exec(route)?.[1],
  getBuildThread: (_scope: string, id: string) => (id === "ghost" ? undefined : { id, title: id }),
}));
vi.mock("@features/settings", () => ({ openSettings: mocks.openSettings }));
vi.mock("./askedChat", () => ({
  text: (value: unknown) => (typeof value === "string" ? value.trim() : ""),
  threadInFront: () => undefined,
  threadOf: async () => undefined,
}));
vi.mock("./toolkitTools", () => ({ toolkitNow: () => null, webpagesInFront: () => [] }));
vi.mock("./windowsTools", () => ({ openWindows: async () => [] }));
vi.mock("@app/shell/searchStore", () => ({
  useSearchDialog: { getState: () => ({ open: false }) },
}));
vi.mock("@app/windows", async (actual) => ({
  ...(await actual<Record<string, unknown>>()),
  openRouteInNewWindow: mocks.newWindow,
  spacesSnapshot: () => ({ spaces: [] }),
}));

import { useWorkspaceStore, workspaceSurfaceFromRoute } from "@app/windows";
import { tabTools } from "./tabTools";

const here = { spaceId: "sp", buildScope: "s", runId: "r", cancelled: () => false };
const store = () => useWorkspaceStore.getState();
const chat = (id: string) => `/build?thread=${id}`;
const openChat = (id: string) =>
  store().addTab({ ...workspaceSurfaceFromRoute(chat(id))!, route: chat(id) }).id;
const list = () => tabTools["tabs.list"]({}).tabs;
const front = () => list().find((tab) => tab.inFront)!;

beforeEach(() => {
  vi.clearAllMocks();
  store().reset();
  openChat("one");
});

it("opens a tab behind the one its owner has in front", () => {
  const opened = tabTools["tabs.open"]({ route: chat("two") }, here);
  expect(opened).toMatchObject({ route: chat("two"), inFront: false });
  expect(front().panes[0]!.route).toBe(chat("one"));
  expect(list()).toHaveLength(2);
});

it("refuses an address that leads nowhere", () => {
  const open = (input: Record<string, unknown>) => () => tabTools["tabs.open"](input, here);
  expect(open({})).toThrow(/page/);
  expect(open({ route: "https://example.com" })).toThrow(/browser_open/);
  expect(open({ route: chat("ghost") })).toThrow(/no thread "ghost"/);
  expect(open({ page: "settings" })).toThrow(/show true/);
  expect(() => tabTools["tabs.show"]({ tabId: "layout:none" })).toThrow(/tabs_list/);
});

it("splits a pane and closes it again, with the owner's tab still in front", async () => {
  const other = tabTools["tabs.open"]({ route: chat("two") }, here);
  const third = tabTools["tabs.open"]({ route: chat("three") }, here);
  if (!("tabId" in other) || !("tabId" in third)) throw new Error("No tab.");
  await tabTools["tabs.move"]({
    tabId: third.tabId,
    to: "split",
    paneId: other.paneId,
    direction: "down",
  });
  expect(front().panes[0]!.route).toBe(chat("one"));
  const split = list().find((tab) => tab.panes.length === 2)!;
  expect(split.panes.map(({ route }) => route)).toEqual([chat("two"), chat("three")]);
  expect(split.splits).toHaveLength(1);

  tabTools["panes.resize"]({ splitId: split.splits![0]!.splitId, ratio: 0.3 });
  expect(list().find((tab) => tab.splits)!.splits![0]!.ratio).toBeCloseTo(0.3);
  tabTools["panes.close"]({ paneId: split.panes[1]!.paneId });
  expect(list().every((tab) => tab.panes.length === 1)).toBe(true);
  expect(front().panes[0]!.route).toBe(chat("one"));
  expect(() => tabTools["panes.close"]({ paneId: front().panes[0]!.paneId })).toThrow(/tabs_close/);
});

it("closes a tab and brings it back behind", () => {
  const two = tabTools["tabs.open"]({ route: chat("two") }, here);
  if (!("tabId" in two)) throw new Error("No tab.");
  tabTools["tabs.close"]({ tabId: two.tabId });
  expect(list()).toHaveLength(1);
  expect(tabTools["tabs.list"]({}).closed).toHaveLength(1);
  expect(tabTools["tabs.reopen"]({})).toMatchObject({ route: chat("two"), inFront: false });
  expect(() => tabTools["tabs.reopen"]({ index: 4 })).toThrow(/Nothing was closed/);
});

it("moves a tab to a new window only in front of its owner", async () => {
  const { tabId } = front();
  const move = (show: boolean) => tabTools["tabs.move"]({ tabId, to: "window", show });
  await expect(move(false)).rejects.toThrow(/show true/);
  expect(mocks.newWindow).not.toHaveBeenCalled();
  await move(true);
  expect(mocks.newWindow).toHaveBeenCalledWith(chat("one"));
  expect(list()).toHaveLength(0);
});
