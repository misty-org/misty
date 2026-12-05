import { useEffect, useMemo, useState } from "react";
import {
  fetchHistory,
  fetchSuggestions,
  isPreviewTab,
  pageLabel,
  searchAddress,
  shownAddress,
  SiteIcon,
  useWebTabs,
  webTabRouteFor,
  webTabRoutePrefix,
  type SearchSuggestion,
  type VisitedPage,
} from "@/features/browser";
import { fieldScore } from "./search_rank";
import type { OpenIn, SearchHit } from "./search_types";
const google = "https://www.google.com/";

const web = (url: string) => /^https?:\/\//i.test(url);

function startsHost(typed: string, url: string) {
  if (/\s/.test(typed)) return false;
  const host = shownAddress(url).host.toLowerCase();
  return Boolean(host) && host.startsWith(typed.toLowerCase().replace(/^https?:\/\/(www\.)?/, ""));
}

function pageMatch(words: string, url: string, title: string) {
  if (startsHost(words, url)) return 10;
  const { host, rest } = shownAddress(url);
  return fieldScore(words, title || host, host, rest);
}

export function useWebHits({
  words,
  off,
  openRoute,
  openTab,
  openIn,
}: {
  words: string;
  off: boolean;
  openRoute(route: string): void;
  openTab(route: string): void;
  openIn(route: string, place: OpenIn): void;
}) {
  const tabs = useWebTabs((state) => state.tabs);
  const [found, setFound] = useState<{
    key: string;
    history: VisitedPage[];
    suggestions: SearchSuggestion[];
  }>({ key: "", history: [], suggestions: [] });
  const key = off ? "" : words;

  useEffect(() => {
    if (!key) return;
    let current = true;
    const timer = window.setTimeout(() => {
      void Promise.all([fetchHistory(key, 8), fetchSuggestions(key)]).then(
        ([history, suggestions]) => {
          if (current) setFound({ key, history, suggestions });
        },
      );
    }, 120);
    return () => {
      current = false;
      window.clearTimeout(timer);
    };
  }, [key]);

  return useMemo(() => {
    if (!key) return [];
    const hits: SearchHit[] = [];
    const seen = new Set<string>();
    const page = (url: string, title: string, faviconUrl?: string) => ({
      title: pageLabel(url, title.replace(/^\(\d+\+?\)\s+/, "")),
      icon: <SiteIcon url={url} icon={faviconUrl} />,
      link: url,
    });

    for (const tab of Object.values(tabs)) {
      if (!web(tab.url) || isPreviewTab(tab.id)) continue;
      const match = pageMatch(key, tab.url, tab.title);
      if (!match) continue;
      seen.add(tab.url);
      const route = `${webTabRoutePrefix}${tab.id}`;
      hits.push({
        id: `tab:${tab.id}`,
        kind: "web",
        group: "Web",
        detail: "Switch to tab",
        match: match + 1,
        ...page(tab.url, tab.title, tab.faviconUrl),
        preview: { page: tab.url, live: true, muted: true },
        open: () => openRoute(route),
      });
    }

    if (found.key === key) {
      for (const row of found.history) {
        if (!web(row.url) || seen.has(row.url)) continue;
        const match = pageMatch(key, row.url, row.title);
        if (!match) continue;
        seen.add(row.url);
        hits.push({
          id: `history:${row.url}`,
          kind: "web",
          group: "Web",
          detail: shownAddress(row.url).host,
          match,
          ...page(row.url, row.title),
          preview: { page: row.url, live: true },
          open: () => openTab(webTabRouteFor(row.url)),
          openIn: (place) => openIn(webTabRouteFor(row.url), place),
        });
      }
      let sites = 0;
      let queries = 0;
      for (const item of found.suggestions) {
        if (item.kind === "site") {
          if (seen.has(item.url) || sites >= 2) continue;
          seen.add(item.url);
          sites++;
          hits.push({
            id: `site:${item.url}`,
            kind: "web",
            group: "Web",
            detail: shownAddress(item.url).host,
            match: 1.5,
            ...page(item.url, item.text),
            preview: { page: item.url, live: true },
            open: () => openTab(webTabRouteFor(item.url)),
            openIn: (place) => openIn(webTabRouteFor(item.url), place),
          });
          continue;
        }
        if (queries >= 3 || item.text.trim().toLowerCase() === key.toLowerCase()) continue;
        queries++;
        const address = searchAddress(item.text);
        hits.push({
          id: `suggest:${item.text}`,
          kind: "web",
          group: "Web",
          title: item.text,
          detail: "Google",
          icon: <SiteIcon url={google} />,
          match: 1,
          link: address,
          preview: { page: address, live: true },
          open: () => openTab(webTabRouteFor(address)),
          openIn: (place) => openIn(webTabRouteFor(address), place),
        });
      }
    }
    return hits;
  }, [key, tabs, found, openRoute, openTab, openIn]);
}
