import type { BrowserAddressEntry } from "@misty/ui";
import { useEffect, useState } from "react";
import { useProfileWindowStore, useSpaceWindowStore } from "@/features/app-windows";
import { useAgentAccountId } from "@/features/agents/personal/agent_account";
import { MAX_VIEWS, useAgentBrowser, type AgentBrowserView } from "./agent_browser_store";

import { useSettingsStore } from "@/features/settings";
import { booleanSetting } from "@/features/settings/settings_values";
import { agentTab } from "@/features/agents/tabs/agent_tabs";
import { forgetClosedPages } from "./closed_browser_pages";
import { rankBrowserTopSites, type RecentVisit } from "./browser_top_sites";

const maxEntries = 100;
interface Recents {
  last: string;
  items: RecentVisit[];
  removed?: RecentVisit;
}

// Keep sign-in handoffs, credentials and non-web locations out of suggestions.
export function recentPage(raw: string | undefined, title = ""): BrowserAddressEntry | undefined {
  if (!raw || raw.length > 4096) return;
  try {
    const page = new URL(raw);
    if (!["http:", "https:"].includes(page.protocol) || page.username || page.password) return;
    const sensitive = /^(code|state)$|token|password|secret|api[_-]?key|signature/i;
    const fragment = new URLSearchParams(page.hash.slice(1).split("?").pop());
    if ([...page.searchParams.keys(), ...fragment.keys()].some((key) => sensitive.test(key)))
      return;
    return { url: page.href, title: title.trim().slice(0, 256) };
  } catch {
    return;
  }
}

/** In-memory history for the current browser pane, separate from the saved tab list. */
export function useBrowserRecents(
  conversation: string | undefined,
  view: AgentBrowserView | undefined,
  enabled: boolean,
) {
  const keep = useSettingsStore((state) =>
    booleanSetting(state.settings?.document ?? {}, "general", "browser_session_history", true),
  );
  useEffect(() => {
    if (!keep) forgetClosedPages();
  }, [keep]);
  const account = useAgentAccountId();
  const { profile, windowId } = useProfileWindowStore();
  const space = useSpaceWindowStore((s) => s.identity.spaceId);
  const session = JSON.stringify([account, profile.id, windowId, space, conversation]);
  const tabs = useAgentBrowser((state) => state.tabs);
  const current = view?.tabs.includes(view.shownScope) ? tabs[view.shownScope] : undefined;
  const viewId = current?.privateProfile ? undefined : view?.id;
  const [record, setRecord] = useState(() => ({ session, views: new Map<string, Recents>() }));
  const history =
    keep && viewId && record.session === session ? record.views.get(viewId) : undefined;
  const entries = history?.items ?? [];
  const byPerson = !!current && !!agentTab(current.scopeId)?.byPerson;
  const url = enabled && viewId && current?.viewId && !current.loading ? current.url : undefined;
  const title = current?.title;
  useEffect(() => {
    const page = recentPage(url, title);
    const now = Date.now();
    setRecord((state) => {
      const next =
        state.session === session ? state : { session, views: new Map<string, Recents>() };
      if (!keep) return next.views.size ? { session, views: new Map<string, Recents>() } : next;
      if (!viewId || !page) return next;
      const previous = state.views.get(viewId);
      // A late title event cannot undo Clear history or Shift+Delete. Never
      // carry an unchanged page through an account or Space transition.
      if (
        previous?.last === page.url &&
        (state !== next ||
          previous.items[0]?.url !== page.url ||
          previous.items[0].title === page.title)
      )
        return next;
      const items = next.views.get(viewId)?.items ?? [];
      const prior = items.find((entry) => entry.url === page.url);
      const titleOnly = previous?.last === page.url && !!prior;
      const visit = {
        ...page,
        byPerson,
        lastVisitedAt: titleOnly ? prior.lastVisitedAt : now,
        visitCount: (prior?.visitCount ?? 0) + (titleOnly ? 0 : 1),
      };
      const rest = items.filter((entry) => entry.url !== page.url);
      const views = new Map(next.views);
      views.delete(viewId);
      views.set(viewId, { last: page.url, items: [visit, ...rest.slice(0, maxEntries - 1)] });
      if (views.size > MAX_VIEWS) views.delete(views.keys().next().value!);
      return { session, views };
    });
  }, [session, viewId, url, title, keep, byPerson]);

  const forget = (removed?: string, undoable = false) => {
    if (viewId && keep && enabled) forgetClosedPages(session, removed ? [removed] : undefined);
    setRecord((state) => {
      if (!viewId || state.session !== session) return state;
      const previous = state.views.get(viewId);
      if (!previous) return state;
      const views = new Map(state.views);
      views.set(viewId, {
        ...previous,
        removed: undoable ? previous.items.find((entry) => entry.url === removed) : undefined,
        items: removed ? previous.items.filter((entry) => entry.url !== removed) : [],
      });
      return { session, views };
    });
  };
  const undo = () =>
    setRecord((state) => {
      if (!viewId || state.session !== session || !keep) return state;
      const before = state.views.get(viewId);
      if (!before?.removed || before.removed !== history?.removed) return state;
      const views = new Map(state.views);
      views.set(viewId, {
        last: before.last,
        items: [...before.items, before.removed]
          .sort((a, b) => b.lastVisitedAt - a.lastVisitedAt)
          .slice(0, maxEntries),
      });
      return { session, views };
    });
  // The manager owns the undo closure only while open. Neither removed rows
  // nor per-view queries are retained after dismissal, a lock or a scope change.
  const removeHistory = (urls: readonly string[]) => {
    if (!keep || !enabled || !history || !viewId) return;
    const selected = new Set(urls);
    const removed = history.items.filter((item) => selected.has(item.url));
    if (!removed.length) return;
    forgetClosedPages(session, urls);
    setRecord((state) => {
      if (state.session !== session || state.views.get(viewId) !== history) return state;
      const views = new Map(state.views);
      views.set(viewId, {
        last: history.last,
        items: history.items.filter((item) => !selected.has(item.url)),
      });
      return { session, views };
    });
    return () =>
      setRecord((state) => {
        const before = state.views.get(viewId);
        if (state.session !== session || !before) return state;
        const present = new Set(before.items.map((item) => item.url));
        const items = [...before.items, ...removed.filter((item) => !present.has(item.url))]
          .sort((a, b) => b.lastVisitedAt - a.lastVisitedAt)
          .slice(0, maxEntries);
        const views = new Map(state.views);
        views.set(viewId, { ...before, items });
        return { session, views };
      });
  };
  const open: BrowserAddressEntry[] = [];
  if (enabled && view && !current?.privateProfile) {
    for (const scope of view.tabs) {
      const tab = tabs[scope];
      if (!tab || tab.privateProfile || tab.scopeId !== scope || view.shownScope === scope)
        continue;
      const page = recentPage(tab.url, tab.title);
      if (page) open.push({ ...page, tab: scope });
    }
  }
  return {
    session,
    owner: JSON.stringify([session, view?.id, current?.privateProfile?.id]),
    profileName: profile.name,
    entries: [...open, ...entries],
    historyTools: {
      enabled: keep && !current?.privateProfile,
      visits: entries,
      remove: removeHistory,
    },
    keep: keep && !current?.privateProfile,
    sites: rankBrowserTopSites(entries, entries[0]?.lastVisitedAt ?? 0),
    removeSite: (url: string) => forget(url, true),
    undo: history?.removed ? undo : undefined,
    remove: (url: string) => forget(url),
    clear: () => forget(),
  };
}
