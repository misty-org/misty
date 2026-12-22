import { beforeEach, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
const windows = vi.hoisted(() => ({
  adoptedPages: new Map<string, string>(),
  desiredVisibleRuntimeIds: new Set<string>(),
  visibleRuntimeIds: new Set<string>(),
  lastBounds: new Map<string, string>(),
  serializeBounds: (bounds: object) => JSON.stringify(bounds),
  enqueue: vi.fn((_id: string, task: () => Promise<void>) => task()),
  setBrowserPagePresented: vi.fn(),
  cancelDeferredHide: vi.fn(),
  completeHandoff: vi.fn(),
  deferHideUntilHandoff: vi.fn(),
  hasPendingHandoff: vi.fn(() => false),
  markBrowserPerf: vi.fn(),
  hideRequest: (id: string) => ({ id, keepLive: true }),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@/features/app-windows", () => windows);

import { hideAdoptedBrowserPage, showAdoptedBrowserPage } from "./browser_adopted_pages";
import { hideBrowserRuntime } from "./browser_runtime_visibility";

const bounds = { x: 0, y: 0, width: 400, height: 300 };
const commands = (name: string) =>
  invoke.mock.calls.filter(([command]) => command === name).map(([, args]) => args.request);

beforeEach(() => {
  windows.adoptedPages.clear();
  windows.desiredVisibleRuntimeIds.clear();
  windows.visibleRuntimeIds.clear();
  windows.lastBounds.clear();
  for (const fn of [
    windows.setBrowserPagePresented,
    windows.cancelDeferredHide,
    windows.completeHandoff,
    windows.deferHideUntilHandoff,
    windows.markBrowserPerf,
  ])
    fn.mockReset();
  windows.hasPendingHandoff.mockReset().mockReturnValue(false);
  windows.enqueue.mockClear();
  invoke.mockReset().mockImplementation(async (command: string) => {
    if (command === "browser_webview_reconcile") return true;
    if (command === "browser_webview_held") return false;
    return undefined;
  });
});

it("places a page where it was asked and shows it once it has painted", async () => {
  await showAdoptedBrowserPage("page-1", "web-page:page-1", bounds);
  expect(commands("browser_webview_reconcile")).toEqual([
    { id: "page-1", nativeLiveResize: false, ...bounds },
  ]);
  expect(commands("browser_webview_held")).toEqual([{ id: "page-1" }]);
  expect(windows.visibleRuntimeIds.has("page-1")).toBe(true);
  expect(windows.setBrowserPagePresented).toHaveBeenLastCalledWith("page-1", true);
  expect(windows.completeHandoff).toHaveBeenCalledWith("page-1");
  await showAdoptedBrowserPage("page-1", "web-page:page-1", bounds);
  expect(commands("browser_webview_reconcile")).toHaveLength(1);
  await showAdoptedBrowserPage("page-1", "web-page:page-1", { ...bounds, width: 500 });
  expect(commands("browser_webview_reconcile")).toHaveLength(2);
  expect(commands("browser_webview_held")).toHaveLength(1);
});

it("holds a page back until its first paint", async () => {
  invoke.mockImplementation(
    async (command: string) =>
      command === "browser_webview_reconcile" || command === "browser_webview_held",
  );
  await showAdoptedBrowserPage("page-1", "key", bounds);
  expect(windows.setBrowserPagePresented).toHaveBeenLastCalledWith("page-1", false);
  expect(windows.completeHandoff).not.toHaveBeenCalled();
});

it("forgets a page the window no longer has", async () => {
  invoke.mockResolvedValue(false);
  await showAdoptedBrowserPage("page-1", "key", bounds);
  expect(windows.visibleRuntimeIds.has("page-1")).toBe(false);
  expect(windows.setBrowserPagePresented).toHaveBeenCalledWith("page-1", false);
});

it("takes only the latest place while one is queued", async () => {
  let run: () => Promise<void> = async () => undefined;
  windows.enqueue.mockImplementationOnce((_id, task) => {
    run = task;
    return Promise.resolve();
  });
  await showAdoptedBrowserPage("page-1", "key", bounds);
  await showAdoptedBrowserPage("page-1", "key", { ...bounds, height: 100 });
  await run();
  expect(commands("browser_webview_reconcile")).toEqual([
    { id: "page-1", nativeLiveResize: false, ...bounds, height: 100 },
  ]);
});

it("hides a page that is no longer wanted when it is placed", async () => {
  let run: () => Promise<void> = async () => undefined;
  windows.enqueue.mockImplementationOnce((_id, task) => {
    run = task;
    return Promise.resolve();
  });
  await showAdoptedBrowserPage("page-1", "key", bounds);
  windows.desiredVisibleRuntimeIds.delete("page-1");
  await run();
  expect(commands("browser_webview_reconcile")).toEqual([]);
});

it("hides an adopted page and lets it go", async () => {
  await hideAdoptedBrowserPage("page-unknown");
  expect(commands("browser_webview_hide")).toEqual([]);
  await showAdoptedBrowserPage("page-1", "key", bounds);
  await hideAdoptedBrowserPage("page-1");
  expect(commands("browser_webview_hide")).toEqual([
    { id: "page-1", keepLive: true, replaced: false },
  ]);
  expect(windows.adoptedPages.has("page-1")).toBe(false);
  expect(windows.lastBounds.has("page-1")).toBe(false);
  expect(windows.setBrowserPagePresented).toHaveBeenLastCalledWith("page-1", false);
});

it("waits for the next page before hiding the old one", async () => {
  windows.desiredVisibleRuntimeIds.add("page-1");
  const hidden = hideBrowserRuntime("page-1", 200);
  expect(windows.deferHideUntilHandoff).toHaveBeenCalled();
  const handOff = windows.deferHideUntilHandoff.mock.calls[0]![1] as () => void;
  handOff();
  await hidden;
  expect(commands("browser_webview_hide")).toEqual([{ id: "page-1", keepLive: true }]);

  const kept = hideBrowserRuntime("page-2", 200);
  windows.desiredVisibleRuntimeIds.add("page-2");
  (windows.deferHideUntilHandoff.mock.calls[1]![1] as () => void)();
  await kept;
  expect(commands("browser_webview_hide")).toHaveLength(1);
});

it("cancels a queued hide when the page is already wanted again", async () => {
  await showAdoptedBrowserPage("page-1", "key", bounds);
  let flush = async () => {};
  windows.enqueue.mockImplementationOnce((_id, task) => {
    flush = task;
    return Promise.resolve();
  });
  const hiding = hideAdoptedBrowserPage("page-1");
  await showAdoptedBrowserPage("page-1", "key", bounds);
  await flush();
  await hiding;
  expect(commands("browser_webview_hide")).toEqual([]);
  expect(windows.visibleRuntimeIds.has("page-1")).toBe(true);
});

it("keeps the final geometry when a sidebar snaps back during a queued move", async () => {
  await showAdoptedBrowserPage("page-1", "key", bounds);
  let flush = async () => {};
  windows.enqueue.mockImplementationOnce((_id, task) => {
    flush = task;
    return Promise.resolve();
  });
  await showAdoptedBrowserPage("page-1", "key", { ...bounds, x: 260 });
  await showAdoptedBrowserPage("page-1", "key", bounds);
  await flush();
  expect(commands("browser_webview_reconcile").at(-1)).toMatchObject(bounds);
});
