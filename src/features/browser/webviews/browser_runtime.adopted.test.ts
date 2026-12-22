import { beforeEach, expect, it, vi } from "vitest";
const native = vi.hoisted(() => ({ invoke: vi.fn(), exists: true }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: native.invoke }));
beforeEach(() => {
  vi.resetModules();
  native.exists = true;
  native.invoke.mockReset().mockImplementation(async (command: string) => {
    if (command === "browser_webview_reconcile") return native.exists;
    if (command === "browser_webview_held") return false;
    return undefined;
  });
});
const bounds = { x: 400, y: 60, width: 600, height: 500 };
const calls = (name: string) => native.invoke.mock.calls.filter(([command]) => command === name);
const load = async () => ({
  ...(await import("./browser_runtime")),
  ...(await import("@/features/app-windows")),
});

it("shows an agent's page through a reconcile, never creating it", async () => {
  const runtime = await load();
  await runtime.showAdoptedBrowserPage("agent-1", "agent-page:agent-1", bounds);
  expect(calls("browser_webview_create")).toHaveLength(0);
  expect(calls("browser_webview_reconcile")[0]![1]).toEqual({
    request: { id: "agent-1", nativeLiveResize: false, ...bounds },
  });
  expect(runtime.useBrowserRuntimeStore.getState().presented["agent-page:agent-1"]).toBe(true);
  await runtime.showAdoptedBrowserPage("agent-1", "agent-page:agent-1", bounds);
  expect(calls("browser_webview_reconcile")).toHaveLength(1);
});

it("leaves a page its owner closed off screen", async () => {
  const runtime = await load();
  native.exists = false;
  await runtime.showAdoptedBrowserPage("agent-1", "agent-page:agent-1", bounds);
  expect(calls("browser_webview_create")).toHaveLength(0);
  expect(runtime.useBrowserRuntimeStore.getState().presented["agent-page:agent-1"]).toBeFalsy();
});

it("hides an agent's page live and forgets it", async () => {
  const runtime = await load();
  runtime.setBrowserRuntimeKeepLive("agent-1", true);
  await runtime.showAdoptedBrowserPage("agent-1", "agent-page:agent-1", bounds);
  await runtime.hideAdoptedBrowserPage("agent-1");
  expect(calls("browser_webview_hide").slice(-1)[0]![1]).toEqual({
    request: { id: "agent-1", keepLive: true },
  });
  expect(runtime.useBrowserRuntimeStore.getState().presented["agent-page:agent-1"]).toBe(false);
  expect(runtime.adoptedPages.has("agent-1")).toBe(false);
});

it("orders tab switches across delayed native placements without blocking agent panes", async () => {
  const runtime = await load();
  let release!: () => void;
  const gate = new Promise<void>((resolve) => {
    release = resolve;
  });
  native.invoke.mockImplementationOnce(async () => {
    await gate;
    return true;
  });
  const first = runtime.showAdoptedBrowserPage("page-old", "old", bounds);
  await vi.waitFor(() => expect(calls("browser_webview_reconcile")).toHaveLength(1));
  const hide = runtime.hideAdoptedBrowserPage("page-old");
  const next = runtime.showAdoptedBrowserPage("page-new", "next", bounds);
  await runtime.showAdoptedBrowserPage("agent-1", "agent", bounds);
  const order = () => calls("browser_webview_reconcile").map(([, args]) => args.request.id);
  expect(order()).toEqual(["page-old", "agent-1"]);
  release();
  await Promise.all([first, hide, next]);
  expect(order()).toEqual(["page-old", "agent-1", "page-new"]);
  expect(runtime.visibleRuntimeIds.has("page-old")).toBe(false);
  expect(runtime.visibleRuntimeIds.has("page-new")).toBe(true);
});
