import { beforeEach, describe, expect, it, vi } from "vitest";
import { create } from "zustand";
import type * as WebTabsModule from "./web_tabs";
import type * as WebTabStoreModule from "./web_tab_store";
import type * as WebPermissionsModule from "./web_permissions";

type Handler = (event: { payload: unknown }) => void;

const invoke = vi.hoisted(() => vi.fn());
const listeners = vi.hoisted(() => new Map<string, Handler>());
const keepLive = vi.hoisted(() => vi.fn());
const workspace = vi.hoisted(() => ({ store: null as unknown }));

vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: Handler) => {
    listeners.set(name, handler);
    return () => undefined;
  }),
}));
vi.mock("@/shared/platform/tauri", () => import("@/tests/mocks/tauri_host"));
vi.mock("@/features/app-windows", () => ({
  browserHomeUrl: () => "https://www.google.com/",
  setBrowserRuntimeKeepLive: keepLive,
  get useWorkspaceStore() {
    return workspace.store;
  },
  workspaceTabsById: (state: { routes: string[] }) =>
    new Map(state.routes.map((route, index) => [`view-${index}`, { route }])),
}));
vi.mock("./page_prewarm", () => ({
  prewarmTurn: () => ({ ready: Promise.resolve(), release: () => undefined }),
  shownPageBox: (host?: HTMLElement | null) =>
    host && !host.hidden ? { x: 10, y: 20, width: 300, height: 200 } : null,
  shownPageSize: () => ({ x: 0, y: 0, width: 1024, height: 768 }),
  whenPageHostShown: () => ({ shown: Promise.resolve(), stop: () => undefined }),
}));

const workspaceStore = create<{ routes: string[] }>(() => ({ routes: [] }));
workspace.store = workspaceStore;

let tabs: typeof WebTabsModule;
let store: typeof WebTabStoreModule;
let permissions: typeof WebPermissionsModule;

const fire = (name: string, payload: unknown) => listeners.get(`misty://${name}`)!({ payload });
const calls = (command: string) =>
  invoke.mock.calls.filter(([name]) => name === command).map(([, args]) => args.request);
const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

beforeEach(async () => {
  workspaceStore.setState({ routes: [] });
  window.localStorage.clear();
  listeners.clear();
  keepLive.mockReset();
  invoke.mockReset().mockImplementation(async (command: string) => {
    if (command === "browser_webview_nav_state") return { canGoBack: true, canGoForward: false };
    if (command === "browser_webview_find") return { current: 2, total: 5 };
    return undefined;
  });
  vi.resetModules();
  tabs = await import("./web_tabs");
  store = await import("./web_tab_store");
  permissions = await import("./web_permissions");
});

async function openTab(url = "https://example.com/") {
  const route = tabs.webTabRouteFor(url);
  const id = tabs.webTabIdOfRoute(route);
  workspaceStore.setState((state) => ({ routes: [...state.routes, route] }));
  await tabs.wakeWebTab(id, "space-1");
  await settle();
  return { id, viewId: store.webTab(id)!.viewId };
}

describe("tab routes", () => {
  it("reads a tab's id from its route and nothing else", () => {
    const route = tabs.newWebTabRoute();
    expect(route).toMatch(/^\/browser\/web-[\w-]+$/);
    expect(tabs.webTabIdOfRoute(`${route}?x=1#y`)).toBe(route.slice("/browser/".length));
    expect(tabs.webTabIdOfRoute("/chat/web-12345678")).toBe("");
    expect(tabs.webTabIdOfRoute("/browser/other")).toBe("");
  });

  it("opens a route on the address it was given", () => {
    const id = tabs.webTabIdOfRoute(tabs.webTabRouteFor("https://example.com/a"));
    expect(store.webTab(id)?.url).toBe("https://example.com/a");
  });
});

describe("waking a tab", () => {
  it("creates its page once, parked while nothing shows it", async () => {
    const id = tabs.webTabIdOfRoute(tabs.webTabRouteFor("https://example.com/"));
    const [first, second] = await Promise.all([
      tabs.wakeWebTab(id, "space-1"),
      tabs.wakeWebTab(id, "space-1"),
    ]);
    expect(first && second).toBe(true);
    const created = calls("browser_webview_create").filter(
      (request) => request.scopeId === `web-scope-${id}`,
    );
    expect(created).toEqual([
      expect.objectContaining({
        url: "https://example.com/",
        originSpaceId: "space-1",
        parked: true,
        width: 1024,
        height: 768,
      }),
    ]);
    const tab = store.webTab(id)!;
    expect(tab).toMatchObject({ spaceId: "space-1", zoom: 1 });
    expect(calls("browser_webview_hide")).toContainEqual({ id: tab.viewId, keepLive: true });
    expect(keepLive).toHaveBeenCalledWith(tab.viewId, true);
    await expect(tabs.wakeWebTab(id, "space-1")).resolves.toBe(true);
  });

  it("places the page where its host shows it", async () => {
    const id = tabs.webTabIdOfRoute(tabs.webTabRouteFor("https://example.com/"));
    const host = document.createElement("div");
    await tabs.wakeWebTab(id, "space-1", host);
    const created = calls("browser_webview_create").find(
      (request) => request.scopeId === `web-scope-${id}`,
    );
    expect(created).toMatchObject({ parked: false, x: 10, y: 20, width: 300, height: 200 });
    expect(calls("browser_webview_hide")).not.toContainEqual(
      expect.objectContaining({ id: store.webTab(id)!.viewId }),
    );
  });

  it("closes a page that couldn't be made and says so", async () => {
    invoke.mockImplementation(async (command: string) => {
      if (command === "browser_webview_create") throw new Error("no");
    });
    const id = tabs.webTabIdOfRoute(tabs.webTabRouteFor("https://example.com/"));
    await expect(tabs.wakeWebTab(id, "space-1")).resolves.toBe(false);
    expect(calls("browser_webview_close")).not.toHaveLength(0);
    expect(store.webTab(id)!.viewId).toBe("");
  });

  it("gives up when the tab closed while it waited", async () => {
    const id = tabs.webTabIdOfRoute(tabs.webTabRouteFor("https://example.com/"));
    const host = document.createElement("div");
    host.hidden = true;
    const waking = tabs.wakeWebTab(id, "space-1", host);
    store.dropWebTab(id);
    await expect(waking).resolves.toBe(false);
  });

  it("takes the page kept ready for a new tab", async () => {
    tabs.prepareSparePage();
    await settle();
    const spare = calls("browser_webview_create").find((request) =>
      String(request.scopeId).startsWith("web-scope-spare-"),
    )!;
    expect(spare).toMatchObject({ url: "https://www.google.com/", parked: true });
    fire("browser-title", { id: spare.id, title: "Google" });
    fire("browser-favicon", { id: spare.id, url: "https://www.google.com/favicon.ico" });
    fire("browser-page", { id: spare.id, url: "https://www.google.com/", phase: "finished" });

    const home = tabs.webTabIdOfRoute(tabs.webTabRouteFor(""));
    await tabs.wakeWebTab(home, "space-1");
    expect(store.webTab(home)).toMatchObject({
      viewId: spare.id,
      title: "Google",
      faviconUrl: "https://www.google.com/favicon.ico",
      loading: false,
    });
    expect(calls("browser_webview_navigate")).toEqual([]);
  });

  it("hands the kept page to a tab opening on the home page", async () => {
    tabs.prepareSparePage();
    await settle();
    const spare = calls("browser_webview_create")[0];
    const id = tabs.webTabIdOfRoute(tabs.webTabRouteFor("https://www.google.com/"));
    await tabs.wakeWebTab(id, "space-1");
    expect(store.webTab(id)).toMatchObject({ viewId: spare.id });
    expect(calls("browser_webview_navigate")).toEqual([]);
  });

  it("keeps the kept page for the home page when a tab opens elsewhere", async () => {
    tabs.prepareSparePage();
    await settle();
    const spare = calls("browser_webview_create")[0];
    const id = tabs.webTabIdOfRoute(tabs.webTabRouteFor("https://example.com/"));
    await tabs.wakeWebTab(id, "space-1");
    expect(store.webTab(id)?.viewId).not.toBe(spare.id);
  });

  it("drops the kept page when it fails to load", async () => {
    tabs.prepareSparePage();
    await settle();
    const spare = calls("browser_webview_create")[0];
    fire("browser-page-failed", { id: spare.id, url: "", offline: true, message: "Offline" });
    expect(calls("browser_webview_close")).toContainEqual({ id: spare.id });
    expect(keepLive).toHaveBeenCalledWith(spare.id, false);
  });
});

describe("going somewhere", () => {
  it("turns typed words into a Google search and remembers them", async () => {
    const { id, viewId } = await openTab();
    await tabs.goTo(id, "best pizza", "space-1");
    const url = "https://www.google.com/search?q=best%20pizza";
    expect(calls("browser_history_record")).toContainEqual({ url, title: "", typed: true });
    expect(calls("browser_webview_navigate")).toContainEqual({ id: viewId, url });
    expect(store.webTab(id)).toMatchObject({ url, loading: true });
  });

  it("does nothing for blank text", async () => {
    const { id } = await openTab();
    await tabs.goTo(id, "  ", "space-1");
    expect(calls("browser_history_record")).toEqual([]);
  });

  it("wakes a sleeping tab on the new address", async () => {
    const id = tabs.webTabIdOfRoute(tabs.webTabRouteFor("https://example.com/"));
    await tabs.goTo(id, "example.org", "space-1");
    expect(
      calls("browser_webview_create").find((request) => request.scopeId === `web-scope-${id}`),
    ).toMatchObject({ url: "https://example.org/" });
  });

  it("stops loading when the page can't be reached", async () => {
    const { id } = await openTab();
    invoke.mockImplementation(async (command: string) => {
      if (command === "browser_webview_navigate") throw new Error("no");
    });
    await tabs.goTo(id, "example.org", "space-1");
    expect(store.webTab(id)!.loading).toBe(false);
  });

  it("sends back, forward, reload and stop to the page", async () => {
    const { id, viewId } = await openTab();
    tabs.goBack(id);
    tabs.goForward(id);
    tabs.reload(id);
    tabs.stopLoading(id);
    for (const command of [
      "browser_webview_back",
      "browser_webview_forward",
      "browser_webview_reload",
      "browser_webview_stop",
    ])
      expect(calls(command)).toEqual([{ id: viewId }]);
    tabs.goBack("web-missing1");
    expect(calls("browser_webview_back")).toHaveLength(1);
  });

  it("tries a failed page's address again on reload", async () => {
    const { id, viewId } = await openTab();
    store.updateWebTab(id, {
      failure: { url: "https://down.example/", offline: false, message: "Gone" },
    });
    tabs.reload(id);
    expect(store.webTab(id)).toMatchObject({ failure: undefined, loading: true });
    expect(calls("browser_webview_navigate")).toContainEqual({
      id: viewId,
      url: "https://down.example/",
    });
    expect(calls("browser_webview_reload")).toEqual([]);
  });

  it("zooms between half and three times", async () => {
    const { id, viewId } = await openTab();
    tabs.setZoom(id, 5);
    expect(store.webTab(id)!.zoom).toBe(3);
    tabs.setZoom(id, 0.1);
    tabs.setZoom(id, 1.234);
    expect(calls("browser_webview_set_zoom")).toEqual([
      { id: viewId, factor: 3 },
      { id: viewId, factor: 0.5 },
      { id: viewId, factor: 1.23 },
    ]);
    const sleeping = tabs.webTabIdOfRoute(tabs.webTabRouteFor("https://a.com/"));
    tabs.setZoom(sleeping, 2);
    expect(store.webTab(sleeping)!.zoom).toBe(1);
  });

  it("finds text in the page", async () => {
    const { id, viewId } = await openTab();
    await expect(tabs.findInPage(id, "pizza", "next", true)).resolves.toEqual({
      current: 2,
      total: 5,
    });
    expect(calls("browser_webview_find")).toEqual([
      { id: viewId, query: "pizza", direction: "next", matchCase: true },
    ]);
    await expect(tabs.findInPage("web-missing1", "x", "next", false)).resolves.toEqual({
      current: 0,
      total: 0,
    });
    invoke.mockRejectedValue(new Error("no"));
    await expect(tabs.findInPage(id, "x", "previous", false)).resolves.toEqual({
      current: 0,
      total: 0,
    });
  });
});

describe("what the page reports", () => {
  it("follows a load from start to finish and records it in history", async () => {
    const { id, viewId } = await openTab();
    store.updateWebTab(id, { title: "Example" });
    fire("browser-page", { id: viewId, url: "https://example.com/next", phase: "started" });
    expect(store.webTab(id)).toMatchObject({ loading: true, url: "https://example.com/next" });
    fire("browser-page", { id: viewId, url: "about:blank", phase: "navigated" });
    expect(store.webTab(id)!.url).toBe("https://example.com/next");
    fire("browser-page", { id: viewId, url: "https://example.com/next", phase: "finished" });
    expect(store.webTab(id)!.loading).toBe(false);
    expect(calls("browser_history_record")).toContainEqual({
      url: "https://example.com/next",
      title: "Example",
      typed: false,
    });
    await settle();
    expect(store.webTab(id)).toMatchObject({ canGoBack: true, canGoForward: false });
  });

  it("ignores pages that belong to no tab", async () => {
    await openTab();
    fire("browser-page", { id: "page-other", url: "https://x.com/", phase: "finished" });
    fire("browser-stopped", { id: "page-other" });
    fire("browser-title", { id: "page-other", title: "X" });
    fire("browser-page-failed", { id: "page-other", url: "", offline: false, message: "" });
    expect(calls("browser_history_record")).toEqual([]);
  });

  it("says a page failed to load", async () => {
    const { id, viewId } = await openTab();
    fire("browser-page-failed", {
      id: viewId,
      url: "https://down.example/",
      offline: true,
      message: "Offline",
    });
    expect(store.webTab(id)).toMatchObject({
      loading: false,
      url: "https://down.example/",
      failure: { url: "https://down.example/", offline: true, message: "Offline" },
    });
    fire("browser-page-failed", { id: viewId, url: "data:x", offline: false, message: "Bad" });
    expect(store.webTab(id)!.failure!.url).toBe("https://down.example/");
  });

  it("stops loading, takes the title and favicon", async () => {
    const { id, viewId } = await openTab();
    store.updateWebTab(id, { loading: true });
    fire("browser-stopped", { id: viewId });
    expect(store.webTab(id)!.loading).toBe(false);
    fire("browser-title", { id: viewId, title: "  " });
    fire("browser-title", { id: viewId, title: " Example Domain " });
    expect(store.webTab(id)!.title).toBe("Example Domain");
    expect(calls("browser_history_set_title")).toEqual([
      { url: "https://example.com/", title: "Example Domain" },
    ]);
    fire("browser-favicon", { id: viewId, url: "javascript:alert(1)" });
    expect(store.webTab(id)!.faviconUrl).toBeUndefined();
    fire("browser-favicon", { id: viewId, url: "https://example.com/favicon.ico" });
    expect(store.webTab(id)!.faviconUrl).toBe("https://example.com/favicon.ico");
  });

  it("asks a tab's permission and refuses pages with no tab", async () => {
    const { viewId } = await openTab();
    const ask = { id: "ask-1", page: viewId, origin: "https://example.com", kinds: ["camera"] };
    fire("browser-permission", ask);
    expect(permissions.useWebPermissionAsks.getState().asks).toEqual([ask]);
    fire("browser-permission", { ...ask, id: "ask-2", page: "page-other" });
    expect(calls("browser_site_permission_answer")).toEqual([
      { id: "ask-2", allow: false, remember: false },
    ]);
  });
});

describe("closing", () => {
  it("closes the page with its tab", async () => {
    const { id, viewId } = await openTab();
    tabs.closeWebTab(id);
    expect(store.webTab(id)).toBeUndefined();
    expect(calls("browser_webview_close")).toContainEqual({ id: viewId });
    expect(keepLive).toHaveBeenCalledWith(viewId, false);
    tabs.closeWebTab("web-missing1");
  });

  it("closes a tab once the window no longer holds it", async () => {
    const kept = await openTab("https://kept.example/");
    const gone = await openTab("https://gone.example/");
    const keptRoute = `/browser/${kept.id}`;
    workspaceStore.setState({ routes: [keptRoute] });
    expect(store.webTab(gone.id)).toBeUndefined();
    expect(store.webTab(kept.id)).toBeDefined();
    expect(calls("browser_webview_close")).toContainEqual({ id: gone.viewId });
  });

  it("lists the open web pages and finds a tab by its store", async () => {
    const { id } = await openTab("https://example.com/");
    store.updateWebTab(id, { title: "Example" });
    const local = tabs.webTabIdOfRoute(tabs.webTabRouteFor("about:blank"));
    expect(tabs.openWebTabs()).toEqual([
      { scopeId: `web-scope-${id}`, url: "https://example.com/", title: "Example" },
    ]);
    expect(tabs.webTabOfScope(`web-scope-${local}`)?.id).toBe(local);
    expect(tabs.webTabOfScope("nope")).toBeUndefined();
  });
});
