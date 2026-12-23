import { afterEach, beforeEach, expect, it, vi } from "vitest";
const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: async () => () => {} }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/shared/platform/native_invoke", () => ({
  invoke: async () => ({ state: null, revision: 0 }),
}));
vi.mock("@/features/settings", () => ({ useSettingsStore: { getState: () => ({}) } }));
vi.mock("@/features/app-windows", () => ({ setBrowserRuntimeKeepLive: vi.fn() }));
vi.mock("@/features/account/core", () => ({}));
vi.mock("@/features/browser/webviews/page_prewarm", () => ({ shownPageBox: () => null }));
const namedProfiles = vi.hoisted(() => ({
  list: [] as { id: string; dataStoreIdentifier: string }[],
}));
vi.mock("@/features/browser/settings/browser_profiles", () => ({
  browserProfilesReady: () => Promise.resolve(),
  generateDataStoreIdentifier: () => "a".repeat(64),
  getBrowserProfiles: () => namedProfiles.list,
}));

import { addTab, browserSettingsReady, openBrowserFor, showTab } from "./browser_tabs";
import { warmBrowserTabs } from "./browser_session";
import { closeTab, livePage, switchTabProfile, wakePage } from "./web_pages";

let owner: string;
let stop = () => {};
const requests = (name: string) =>
  invoke.mock.calls.filter(([cmd]) => cmd === name).map(([, args]) => args.request);

beforeEach(async () => {
  owner = JSON.stringify([crypto.randomUUID(), "profile", "window"]);
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  await browserSettingsReady();
  openBrowserFor(owner);
  invoke.mockReset().mockResolvedValue(undefined);
});
afterEach(() => {
  stop();
  openBrowserFor("");
  vi.useRealTimers();
});

it("warms restored tabs offscreen, reuses them on selection, and closes only the target", async () => {
  const a = addTab("https://a.test/");
  const b = addTab("https://b.test/");
  openBrowserFor("");
  openBrowserFor(owner);
  stop = warmBrowserTabs(owner);
  await vi.advanceTimersByTimeAsync(10);
  expect(requests("browser_webview_create").map((r) => [r.url, r.parked])).toEqual([
    ["https://b.test/", true],
    ["https://a.test/", true],
  ]);
  const view = livePage(a)?.view;
  for (const id of [a, b, a]) {
    showTab(id);
    await wakePage(id, null);
  }
  expect(livePage(a)?.view).toBe(view);
  expect(requests("browser_webview_create")).toHaveLength(2);
  expect(requests("browser_webview_reload")).toHaveLength(0);
  expect(requests("browser_webview_navigate")).toHaveLength(0);
  closeTab(a);
  expect(requests("browser_webview_close")).toEqual([{ id: view }]);
  expect(livePage(b)?.view).toBeTruthy();
  closeTab(b);
});

it("waits for explicit retry after a creation failure", async () => {
  const id = addTab("https://unavailable.test/");
  invoke.mockRejectedValueOnce("CEF unavailable");
  stop = warmBrowserTabs(owner);
  await vi.advanceTimersByTimeAsync(60000);
  expect(livePage(id)?.problem).toBe("CEF unavailable");
  expect(requests("browser_webview_create")).toHaveLength(1);
  await wakePage(id, null);
  expect(livePage(id)?.problem).toBeUndefined();
  expect(requests("browser_webview_create")).toHaveLength(2);
  closeTab(id);
});

it("prioritizes a selected cold tab and stops background work on profile changes", async () => {
  const ids = Array.from({ length: 6 }, (_, i) => addTab(`https://site${i}.test/`));
  stop = warmBrowserTabs(owner);
  await vi.advanceTimersByTimeAsync(10);
  expect(requests("browser_webview_create")).toHaveLength(3);
  showTab(ids[0]!);
  await vi.advanceTimersByTimeAsync(10);
  expect(livePage(ids[0]!)?.view).toBeTruthy();
  openBrowserFor("");
  await vi.advanceTimersByTimeAsync(30000);
  expect(requests("browser_webview_create")).toHaveLength(4);
  expect(requests("browser_webview_close")).toHaveLength(4);
});

it("reopens a live tab in the selected named profile store when switched", async () => {
  const workStore = "b".repeat(64);
  namedProfiles.list = [{ id: "bp-work", dataStoreIdentifier: workStore }];
  try {
    const id = addTab("https://app.test/");
    await wakePage(id, null);
    const firstView = livePage(id)?.view;
    expect(requests("browser_webview_create")[0]?.storeId).toBe("a".repeat(64));

    switchTabProfile(id, "bp-work");
    await vi.advanceTimersByTimeAsync(10);
    expect(requests("browser_webview_close")).toEqual([{ id: firstView }]);
    expect(requests("browser_webview_create")[1]?.storeId).toBe(workStore);
    closeTab(id);
  } finally {
    namedProfiles.list = [];
  }
});
