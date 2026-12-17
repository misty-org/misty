// Orca lib/browser/history/browser-history-match.ts and
// browser-pane/new-tab/BrowserNewTabPage.tsx. Copyright (c) 2026 Lovecast Inc., MIT.
import type { BrowserAddressEntry } from "@misty/ui";

export interface RecentVisit extends BrowserAddressEntry {
  lastVisitedAt: number;
  visitCount: number;
  byPerson: boolean;
}
const MAX_VISIT_COUNT_BONUS = 50;
const RECENCY_BONUS_HOURS = 24;
const SUGGESTED_TILE_LIMIT = 8;

function frecencyScore(entry: RecentVisit, now: number) {
  const ageHours = (now - entry.lastVisitedAt) / (1000 * 60 * 60);
  return (
    Math.min(entry.visitCount, MAX_VISIT_COUNT_BONUS) +
    Math.min(RECENCY_BONUS_HOURS, Math.max(0, RECENCY_BONUS_HOURS - ageHours))
  );
}

function isTopSiteCandidate(entry: RecentVisit) {
  if (!entry.byPerson || entry.tab) return false;
  try {
    const parsed = new URL(entry.url);
    // Do not promote requests with credentials, query strings, fragments,
    // local services, IP literals or private intranet host names to the start page.
    if (
      !["https:", "http:"].includes(parsed.protocol) ||
      parsed.username ||
      parsed.password ||
      parsed.search ||
      parsed.hash ||
      parsed.port
    )
      return false;
    const hostname = parsed.hostname.toLowerCase().replace(/\.$/, "");
    return (
      hostname.includes(".") &&
      !/^\d+(?:\.\d+){3}$/.test(hostname) &&
      !/\.(?:local|localhost|internal|lan)$/.test(hostname)
    );
  } catch {
    return false;
  }
}

export function rankBrowserTopSites(prepared: readonly RecentVisit[], now: number) {
  return prepared
    .filter(isTopSiteCandidate)
    .map((entry) => ({ entry, score: frecencyScore(entry, now) }))
    .sort(
      (a, b) =>
        b.score - a.score ||
        b.entry.lastVisitedAt - a.entry.lastVisitedAt ||
        a.entry.url.localeCompare(b.entry.url),
    )
    .slice(0, SUGGESTED_TILE_LIMIT)
    .map(({ entry }) => ({ url: entry.url, host: new URL(entry.url).host, title: entry.title }));
}
