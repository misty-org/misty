import { invoke } from "@tauri-apps/api/core";
import { useEffect, useMemo, useState } from "react";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { pageLabel } from "@/features/browser/webviews/page_label";
import { browserStore, useBrowserLibrary, useBrowserTabs } from "./browser_tabs";
import { useLocalServers } from "./local_servers";
import { looksLikeAddress, shownAddress } from "./web_address";
import { searchEngine } from "./browser_actions";

export interface Visit {
  url: string;
  title: string;
  lastVisit: number;
}

export type Suggestion = {
  id: string;
  kind: "go" | "search" | "tab" | "local" | "bookmark" | "history";
  label: string;
  detail: string;
  url: string;
  icon?: string;
  removable?: boolean;
};

export const listVisits = (query = "", before?: number, limit = 100): Promise<Visit[]> =>
  hasTauriInternals() && browserStore()
    ? invoke<Visit[]>("browser_history_list", {
        request: { store: browserStore(), query, before, limit },
      })
    : Promise.resolve([]);

export const forgetVisits = (url?: string) =>
  invoke("browser_history_forget", { request: { store: browserStore(), url } });

const suggestVisits = (query: string): Promise<Visit[]> =>
  hasTauriInternals() && browserStore()
    ? invoke<Visit[]>("browser_history_suggest", {
        request: { store: browserStore(), query, limit: 8 },
      }).catch(() => [])
    : Promise.resolve([]);

const askEngine = (typed: string): Promise<string[]> =>
  hasTauriInternals()
    ? invoke<string[]>("browser_search_suggest", { engine: searchEngine(), query: typed }).catch(
        () => [],
      )
    : Promise.resolve([]);

const host = (url: string) => shownAddress(url).split("/")[0]!.toLowerCase();

export function useSuggestions(typed: string, engine: string): Suggestion[] {
  const tabs = useBrowserTabs((state) => state.tabs);
  const active = useBrowserTabs((state) => state.active);
  const localByTerminal = useLocalServers((state) => state.byTerminal);
  const { favorites, bookmarks } = useBrowserLibrary();
  const [found, setFound] = useState<{ typed: string; visits: Visit[] }>({ typed: "", visits: [] });
  const [ideas, setIdeas] = useState<{ typed: string; words: string[] }>({ typed: "", words: [] });
  useEffect(() => {
    if (!typed || looksLikeAddress(typed)) return;
    let current = true;
    const timer = setTimeout(() => {
      void askEngine(typed).then((words) => {
        if (current) setIdeas({ typed, words });
      });
    }, 120);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [typed]);
  useEffect(() => {
    let current = true;
    const visits = typed ? suggestVisits(typed) : listVisits("", undefined, 8).catch(() => []);
    void visits.then((visits) => {
      if (current) setFound({ typed, visits });
    });
    return () => {
      current = false;
    };
  }, [typed]);
  return useMemo(() => {
    const words = typed.toLowerCase();
    const matches = (url: string, title: string) =>
      url.toLowerCase().includes(words) || title.toLowerCase().includes(words);
    const knownOriginIcons = new Map<string, string>();
    for (const site of [...tabs.filter((tab) => !tab.private), ...favorites, ...bookmarks]) {
      if (!site.icon || !site.url) continue;
      const siteHost = host(site.url);
      if (siteHost && !knownOriginIcons.has(siteHost)) knownOriginIcons.set(siteHost, site.icon);
    }
    const row = (
      kind: Suggestion["kind"],
      page: { url: string; title: string; icon?: string },
    ) => ({
      id: `${kind}:${page.url}`,
      kind,
      label: pageLabel(page.url, page.title),
      detail: kind === "tab" ? "Open tab" : shownAddress(page.url),
      url: page.url,
      icon: page.icon ?? (page.url ? knownOriginIcons.get(host(page.url)) : undefined),
      removable: kind === "history",
    });
    const visits = found.typed === typed ? found.visits : [];
    const localServers: Suggestion[] = Object.values(localByTerminal)
      .flat()
      .filter((server) =>
        matches(server.origin, `${server.host}:${server.port} ${server.label ?? ""}`),
      )
      .slice(0, 4)
      .map((server) => ({
        id: `local:${server.origin}`,
        kind: "local",
        label: server.label
          ? `${server.host}:${server.port} (${server.label})`
          : `${server.host}:${server.port} (Local server)`,
        detail: server.label ? `Local server, ${server.label}` : "Local server",
        url: server.origin,
      }));
    const pages: Suggestion[] = [
      ...localServers,
      ...tabs
        .filter(
          (tab) => tab.id !== active && !tab.private && tab.url && matches(tab.url, tab.title),
        )
        .slice(0, 3)
        .map((tab) => ({ ...row("tab", tab), id: `tab:${tab.id}` })),
      ...[...favorites, ...bookmarks]
        .filter((site) => matches(site.url, site.title))
        .slice(0, 3)
        .map((site) => row("bookmark", site)),
      ...visits.map((visit) => row("history", visit)),
    ];
    const seen = new Set<string>();
    const unique = pages.filter((page) => !seen.has(page.url) && seen.add(page.url));
    if (!typed) return unique.slice(0, 8);
    const asked: Suggestion[] = (ideas.typed === typed ? ideas.words : [])
      .slice(0, 4)
      .map((word) => ({
        id: `search:${word}`,
        kind: "search",
        label: word,
        detail: `Search ${engine}`,
        url: "",
      }));
    const go: Suggestion = {
      id: "go",
      kind: "go",
      label: typed,
      detail: looksLikeAddress(typed) ? "Open" : `Search ${engine}`,
      url: "",
    };
    // A site whose name starts with what was typed is almost always what is meant.
    const best =
      /\s/.test(typed) ||
      unique.findIndex((page) => page.kind !== "tab" && host(page.url).startsWith(words));
    if (typeof best !== "number" || best < 0) return [go, ...asked, ...unique].slice(0, 8);
    return [unique[best]!, go, ...asked, ...unique.filter((_, index) => index !== best)].slice(
      0,
      8,
    );
  }, [typed, engine, tabs, active, localByTerminal, favorites, bookmarks, found, ideas]);
}
