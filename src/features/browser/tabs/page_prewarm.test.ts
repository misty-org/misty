import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { create } from "zustand";
import type * as PagePrewarmModule from "./page_prewarm";

const stores = vi.hoisted(() => ({ runtime: null as unknown, workspace: null as unknown }));
const bounds = vi.hoisted(() => ({ visibleBrowserBounds: vi.fn() }));
vi.mock("@/features/app-windows", () => ({
  get useBrowserRuntimeStore() {
    return stores.runtime;
  },
  get useWorkspaceStore() {
    return stores.workspace;
  },
}));
vi.mock("@/features/browser/webviews/browser_host_bounds", () => bounds);
vi.mock("./use_web_page_geometry", () => ({
  hostShown: (host: HTMLElement) => !host.closest("[hidden]"),
}));

const runtime = create<{ presented: Record<string, boolean> }>(() => ({ presented: {} }));
const workspace = create<{ n: number }>(() => ({ n: 0 }));
stores.runtime = runtime;
stores.workspace = workspace;

let prewarm: typeof PagePrewarmModule;

beforeEach(async () => {
  runtime.setState({ presented: {} });
  bounds.visibleBrowserBounds
    .mockReset()
    .mockImplementation((host: HTMLElement) =>
      host.isConnected ? { x: 1, y: 2, width: 300, height: 200, cornerRadii: [1, 1, 1, 1] } : null,
    );
  vi.resetModules();
  prewarm = await import("./page_prewarm");
});

afterEach(() => {
  document.body.innerHTML = "";
});

function pageHost(hidden = false) {
  const element = document.createElement("div");
  element.dataset.browserPageHost = "";
  element.hidden = hidden;
  document.body.append(element);
  return element;
}

it("gives a shown host's place and none for a hidden one", () => {
  expect(prewarm.shownPageBox(pageHost())).toEqual({ x: 1, y: 2, width: 300, height: 200 });
  expect(prewarm.shownPageBox(pageHost(true))).toBeNull();
  expect(prewarm.shownPageBox(null)).toBeNull();
});

it("sizes a page like the first shown host, else the window", () => {
  expect(prewarm.shownPageSize()).toEqual({
    x: 0,
    y: 0,
    width: window.innerWidth,
    height: window.innerHeight,
  });
  pageHost(true);
  const pane = document.createElement("div");
  pane.dataset.workspacePane = "";
  document.body.append(pane);
  expect(prewarm.shownPageSize()).toEqual({ x: 1, y: 2, width: 300, height: 200 });
});

it("warms pages one at a time, once the shown page is up and the app is idle", async () => {
  vi.stubGlobal("requestIdleCallback", (done: () => void) => setTimeout(done, 0));
  pageHost();
  const order: string[] = [];
  const first = prewarm.prewarmTurn();
  const second = prewarm.prewarmTurn();
  void first.ready.then(() => order.push("first"));
  void second.ready.then(() => order.push("second"));
  await new Promise((resolve) => setTimeout(resolve, 10));
  expect(order).toEqual([]);
  runtime.setState({ presented: { "web-page:page-1": true } });
  await first.ready;
  await new Promise((resolve) => setTimeout(resolve, 10));
  expect(order).toEqual(["first"]);
  first.release();
  await second.ready;
  expect(order).toEqual(["first", "second"]);
  second.release();
  vi.unstubAllGlobals();
});

it("waits for the app to settle without an idle callback", async () => {
  vi.stubGlobal("requestIdleCallback", undefined);
  vi.useFakeTimers();
  const turn = prewarm.prewarmTurn();
  let ready = false;
  void turn.ready.then(() => {
    ready = true;
  });
  await vi.advanceTimersByTimeAsync(100);
  expect(ready).toBe(false);
  await vi.advanceTimersByTimeAsync(200);
  expect(ready).toBe(true);
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

it("says when a host shows", async () => {
  const host = pageHost(true);
  const watch = prewarm.whenPageHostShown(host);
  let shown = false;
  void watch.shown.then(() => {
    shown = true;
  });
  document.body.setAttribute("data-tab-kept", "");
  await Promise.resolve();
  expect(shown).toBe(false);
  host.hidden = false;
  await watch.shown;
  expect(shown).toBe(true);
  watch.stop();
});
