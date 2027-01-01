import { getCurrentWebview } from "@tauri-apps/api/webview";
import { create } from "zustand";
import { useSettingsStore } from "@features/settings";
import { stringSetting } from "@features/settings/settingsValues";
import { browserSearchEngine } from "@features/browser/browserSearch";
import { hasTauriInternals } from "@shared/platform/tauri";
import { useAgentPages } from "./agentPages";
import {
  addTab,
  changeLibrary,
  updateTab,
  useBrowserTabs,
  webTab,
  type SavedSite,
} from "./browserTabs";
import { focusPage, goTo, livePage } from "./webPages";
import { webAddress } from "./webAddress";

export const searchEngine = () =>
  browserSearchEngine(
    stringSetting(
      useSettingsStore.getState().settings?.document ?? {},
      "general",
      "browser_search_engine",
      "google",
    ),
  );

export interface SearchRequest {
  /** Where the address field is, when the panel opens over it. */
  anchor?: { left: number; top: number; width: number } | null;
  /** The tab the choice opens in. Left out, it opens in a new one. */
  tab?: string;
  group?: string;
  private?: boolean;
}

/** The search panel: where an address is typed, for the open page or for a new tab. */
export const useBrowserSearch = create<{ request: SearchRequest | null }>(() => ({
  request: null,
}));
export const closeSearch = () => useBrowserSearch.setState({ request: null });

function search(request: SearchRequest) {
  const ask = () => useBrowserSearch.setState({ request });
  // A web page may hold the keyboard, and typing would keep going there.
  if (hasTauriInternals()) void getCurrentWebview().setFocus().then(ask, ask);
  else ask();
}

export function editAddress() {
  const box = document.querySelector("[data-browser-address]")?.getBoundingClientRect();
  search({
    tab: useAgentPages.getState().chat
      ? undefined
      : (useBrowserTabs.getState().active ?? undefined),
    anchor: box?.width ? { left: box.left, top: box.top, width: box.width } : null,
  });
}

export const newTab = (group?: string) => search({ group });
export const newPrivateTab = () => search({ private: true });

export function openAddress(
  typed: string,
  to: { tab?: string; group?: string; private?: boolean } = {},
) {
  const url = webAddress(typed, searchEngine());
  if (!url) return;
  const active = to.tab;
  if (!active) {
    addTab(url, { group: to.group, private: to.private });
    return;
  }
  void goTo(active, url, true).then(() => {
    if (livePage(active)?.view) focusPage(active);
  });
}

export const openFavorite = (site: SavedSite) =>
  addTab(site.url, { favorite: site.id, title: site.title, icon: site.icon });

const siteOf = (id: string): SavedSite | null => {
  const tab = webTab(id);
  return tab?.url
    ? { id: crypto.randomUUID(), url: tab.url, title: tab.title, icon: tab.icon }
    : null;
};

export function addFavorite(id: string) {
  const site = siteOf(id);
  if (!site) return;
  changeLibrary((library) =>
    library.favorites.some((item) => item.url === site.url)
      ? library
      : { ...library, favorites: [...library.favorites, site] },
  );
  updateTab(id, { favorite: site.id });
}

export function removeFavorite(id: string) {
  changeLibrary((library) => ({
    ...library,
    favorites: library.favorites.filter((item) => item.id !== id),
  }));
  for (const tab of useBrowserTabs.getState().tabs)
    if (tab.favorite === id) updateTab(tab.id, { favorite: undefined });
}

export function toggleBookmark(id: string) {
  const site = siteOf(id);
  if (!site) return;
  changeLibrary((library) => ({
    ...library,
    bookmarks: library.bookmarks.some((item) => item.url === site.url)
      ? library.bookmarks.filter((item) => item.url !== site.url)
      : [site, ...library.bookmarks],
  }));
}
