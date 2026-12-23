import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { create } from "zustand";
import { setBrowserRuntimeKeepLive } from "@/features/app-windows";
import { shownPageBox } from "@/features/browser/webviews/page_prewarm";
import { useSettingsStore } from "@/features/settings";
import { booleanSetting } from "@/features/settings/settings_values";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  addTab,
  browserStore,
  privateTabsId,
  removeTab,
  showTab,
  tabStore,
  updateTab,
  useBrowserTabs,
  webTab,
} from "./browser_tabs";
import { askedFor, askEnded, forgetAsks, type PermissionAsk } from "./permissions";

export interface LivePage {
  view: string;
  creating?: boolean;
  problem?: string;
  loading: boolean;
  canGoBack: boolean;
  canGoForward: boolean;
  zoom: number;
  muted: boolean;
  failure?: { url: string; offline: boolean; crashed?: boolean; message: string };
}

const idle: LivePage = {
  view: "",
  loading: false,
  canGoBack: false,
  canGoForward: false,
  zoom: 1,
  muted: false,
};

export const useLivePages = create<Record<string, LivePage>>(() => ({}));
export const livePage = (id: string | null) => (id ? useLivePages.getState()[id] : undefined);
export const useLivePage = (id: string | null) =>
  useLivePages((state) => (id ? state[id] : undefined)) ?? idle;

const web = (url: unknown): url is string => typeof url === "string" && /^https?:\/\//i.test(url);
/** An extension's own page, such as its settings, opens as a tab like any other. */
export const extensionPage = (url: string) => /^chrome-extension:\/\/[a-p]{32}\//.test(url);
export const pageScope = (view: string) => `web-${view}`;

function change(id: string, next: Partial<LivePage>) {
  useLivePages.setState((state) => ({ [id]: { ...(state[id] ?? idle), ...next } }));
}

const tabOfView = (view: string) =>
  Object.entries(useLivePages.getState()).find(([, page]) => page.view === view)?.[0];

const keepsHistory = () =>
  booleanSetting(
    useSettingsStore.getState().settings?.document ?? {},
    "general",
    "browser_session_history",
    true,
  );

const remember = (command: string, id: string, url: string, title: string, typed = false) => {
  const store = browserStore();
  if (store && keepsHistory() && !webTab(id)?.private)
    void invoke(command, { request: { store, url, title, typed } }).catch(() => undefined);
};

let following: Promise<void> | undefined;
let subscribed = false;
function followPages() {
  if (following) return following;
  const listeners = [
    listen<{
      id: string;
      url: string;
      loading: boolean;
      canGoBack: boolean;
      canGoForward: boolean;
    }>("misty://browser-page", ({ payload }) => {
      const id = tabOfView(payload.id);
      if (!id) return;
      const was = livePage(id);
      const tab = webTab(id);
      const moved = web(payload.url) && payload.url !== tab?.url;
      if (moved) updateTab(id, { url: payload.url });
      change(id, {
        loading: payload.loading,
        canGoBack: payload.canGoBack,
        canGoForward: payload.canGoForward,
        ...(payload.loading && !was?.loading && { failure: undefined }),
      });
      if ((was?.loading && !payload.loading) || (moved && !payload.loading))
        if (web(payload.url)) remember("browser_history_record", id, payload.url, tab?.title ?? "");
    }),
    listen<{ id: string; title: string }>("misty://browser-title", ({ payload }) => {
      const id = tabOfView(payload.id);
      const title = payload.title.trim();
      if (!id || !title) return;
      updateTab(id, { title });
      const url = webTab(id)?.url;
      if (url) remember("browser_history_title", id, url, title);
    }),
    listen<{ id: string; url: string }>("misty://browser-favicon", ({ payload }) => {
      const id = tabOfView(payload.id);
      if (id && web(payload.url)) updateTab(id, { icon: payload.url });
    }),
    listen<PermissionAsk>("misty://browser-permission", ({ payload }) => {
      if (tabOfView(payload.id)) askedFor(payload);
    }),
    listen<{ askId: string }>("misty://browser-permission-ended", ({ payload }) =>
      askEnded(payload.askId),
    ),
    listen<{ id: string; url: string; offline: boolean; crashed: boolean; message: string }>(
      "misty://browser-page-failed",
      ({ payload }) => {
        const id = tabOfView(payload.id);
        if (id) change(id, { loading: false, failure: payload });
      },
    ),
    listen<{ sourceTabId: string; url: string; disposition: string }>(
      "misty://browser-popup",
      ({ payload }) => {
        const id = tabOfView(payload.sourceTabId);
        if (id && (web(payload.url) || extensionPage(payload.url)))
          addTab(payload.url, {
            after: id,
            background: /BACKGROUND/i.test(payload.disposition),
            ...(payload.disposition === "OFF_THE_RECORD" && { private: true }),
          });
      },
    ),
    listen<{ id: string }>("misty://browser-activated", ({ payload }) => {
      const id = tabOfView(payload.id);
      if (id) showTab(id);
    }),
    listen<{ id: string; byItself?: boolean }>("misty://browser-closed", ({ payload }) => {
      const id = tabOfView(payload.id);
      forgetAsks(payload.id);
      if (!id) return;
      setBrowserRuntimeKeepLive(payload.id, false);
      if (payload.byItself) {
        sleepPage(id);
        removeTab(id);
        return;
      }
      change(id, {
        ...idle,
        failure: undefined,
        creating: false,
        problem: "This page closed unexpectedly.",
      });
    }),
  ];
  following = Promise.all(listeners).then(
    () => undefined,
    (error) => {
      following = undefined;
      for (const listener of listeners) void listener.then((stop) => stop()).catch(() => undefined);
      throw error;
    },
  );
  if (subscribed) return following;
  subscribed = true;
  let owner = useBrowserTabs.getState().owner;
  useBrowserTabs.subscribe((state) => {
    const open = new Set(state.tabs.map((tab) => tab.id));
    for (const id of Object.keys(useLivePages.getState()))
      if (state.owner !== owner || !open.has(id)) sleepPage(id);
    owner = state.owner;
  });
  return following;
}

/** Ends the live page and keeps the tab. It loads again the next time it is shown. */
export function sleepPage(id: string) {
  const view = livePage(id)?.view;
  useLivePages.setState((state) => {
    const next = { ...state };
    delete next[id];
    return next;
  }, true);
  if (!view) return;
  setBrowserRuntimeKeepLive(view, false);
  void invoke("browser_webview_close", { request: { id: view } }).catch(() => undefined);
}

const opening = new Map<string, Promise<void>>();

/** Create offscreen. Only the current, measured host can make its child visible. */
export function wakePage(id: string, host: HTMLElement | null): Promise<void> {
  const tab = webTab(id);
  const existing = livePage(id)?.view;
  if (existing) return opening.get(existing) ?? Promise.resolve();
  if (!tab?.url) return Promise.resolve();
  if (!hasTauriInternals()) {
    change(id, { problem: "Web pages open in the Misty app." });
    return Promise.resolve();
  }
  const view = `page-${crypto.randomUUID()}`;
  const storeId = tabStore(tab);
  const box = shownPageBox(host);
  const current = () => livePage(id)?.view === view && storeId === tabStore(webTab(id));
  setBrowserRuntimeKeepLive(view, true);
  const ready = followPages();
  change(id, { view, creating: true, loading: true, failure: undefined, problem: undefined });
  const work = (async () => {
    try {
      await ready;
      if (livePage(id)?.view !== view) return;
      if (!storeId || !current()) throw new Error("The browser profile is unavailable.");
      await invoke("browser_webview_create", {
        request: {
          id: view,
          scopeId: pageScope(view),
          url: tab.url,
          ...(tab.private ? { privateTabs: privateTabsId() } : { storeId }),
          parked: true,
          ...(box ?? { x: 0, y: 0, width: 1024, height: 768 }),
        },
      });
      if (livePage(id)?.view === view && !current())
        throw new Error("The browser profile changed.");
      if (current()) change(id, { creating: false });
      else await invoke("browser_webview_close", { request: { id: view } }).catch(() => undefined);
    } catch (error) {
      if (livePage(id)?.view === view) {
        const problem =
          typeof error === "string"
            ? error
            : error instanceof Error
              ? error.message
              : "This page couldn't open.";
        change(id, { ...idle, creating: false, problem });
        await invoke("browser_webview_close", { request: { id: view } }).catch(() => undefined);
      }
    } finally {
      if (livePage(id)?.view !== view) setBrowserRuntimeKeepLive(view, false);
      opening.delete(view);
    }
  })();
  opening.set(view, work);
  return work;
}

const run = (id: string, command: string) => {
  const view = livePage(id)?.view;
  if (view) void invoke(command, { request: { id: view } }).catch(() => undefined);
};
export const goBack = (id: string) => run(id, "browser_webview_back");
export const goForward = (id: string) => run(id, "browser_webview_forward");
export const stopPage = (id: string) => run(id, "browser_webview_stop");
export const hardReload = (id: string) => {
  const view = livePage(id)?.view;
  if (view)
    void invoke("browser_webview_reload", {
      request: { id: view, bypassCache: true, scopeId: pageScope(view) },
    }).catch(() => undefined);
};

export function reloadPage(id: string) {
  const page = livePage(id);
  if (page?.failure) void goTo(id, page.failure.url);
  else run(id, "browser_webview_reload");
}

export async function goTo(id: string, url: string, typed = false) {
  if (typed) remember("browser_history_record", id, url, "", true);
  const page = livePage(id);
  updateTab(id, { url, ...(webTab(id)?.url !== url && { title: "", icon: undefined }) });
  if (!page?.view) return wakePage(id, null);
  if (page.creating) await opening.get(page.view);
  if (livePage(id)?.view !== page.view) return;
  change(id, { loading: true, failure: undefined });
  await invoke("browser_webview_navigate", { request: { id: page.view, url } }).catch((error) => {
    if (livePage(id)?.view === page.view)
      change(id, { loading: false, failure: { url, offline: false, message: String(error) } });
  });
}

type Control =
  | { action: "zoom"; value: number }
  | { action: "mute"; value: boolean }
  | { action: "print" }
  | { action: "savePdf" }
  | { action: "download"; value: string }
  | { action: "focus" };
const control = (id: string, what: Control) => {
  const view = livePage(id)?.view;
  return view
    ? invoke("browser_tab_control", { tabId: view, control: what })
    : Promise.reject(new Error("This page is closed."));
};

export const zoomLevels = [0.5, 0.67, 0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3];
export function setZoom(id: string, zoom: number) {
  void control(id, { action: "zoom", value: zoom })
    .then(() => change(id, { zoom }))
    .catch(() => undefined);
}
export function stepZoom(id: string, direction: 1 | -1) {
  const now = livePage(id)?.zoom ?? 1;
  const next =
    direction > 0
      ? zoomLevels.find((level) => level > now)
      : zoomLevels.findLast((level) => level < now);
  if (next) setZoom(id, next);
}
export function toggleMute(id: string) {
  const muted = !livePage(id)?.muted;
  void control(id, { action: "mute", value: muted })
    .then(() => change(id, { muted }))
    .catch(() => undefined);
}
export const focusPage = (id: string) =>
  void control(id, { action: "focus" }).catch(() => undefined);
export const printPage = (id: string) => control(id, { action: "print" });
export const savePdf = (id: string) => control(id, { action: "savePdf" });
/** Saves an address to the downloads folder, signed in as the tab is. */
export const downloadFrom = (id: string, url: string) =>
  control(id, { action: "download", value: url });
export const inspectPage = (id: string) =>
  invoke("browser_devtools_toggle", { tabId: livePage(id)?.view ?? "", open: true });
export const toggleDevTools = (id: string) => {
  const view = livePage(id)?.view;
  if (view) void invoke("browser_devtools_toggle", { tabId: view }).catch(() => undefined);
};

export function closeTab(id: string) {
  sleepPage(id);
  removeTab(id);
}

/** Switches a tab to a named browser profile (`null` for default) and reloads it in that session. */
export function switchTabProfile(id: string, profileId: string | null) {
  const tab = webTab(id);
  if (!tab || tab.private) return;
  const next = profileId || undefined;
  if (tab.profileId === next) return;
  const wasLive = Boolean(livePage(id)?.view);
  sleepPage(id);
  updateTab(id, { profileId: next });
  if (wasLive) void wakePage(id, null);
}
