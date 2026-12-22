import {
  browserSearchEngine,
  browserSearchUrl,
  type BrowserSearchEngine,
} from "@/features/browser/browser_search";

export function looksLikeAddress(typed: string): boolean {
  return (
    /^https?:\/\//i.test(typed) ||
    (!/\s/.test(typed) &&
      (/^(?:localhost|127\.0\.0\.1)(:\d+)?(\/|$)/i.test(typed) ||
        /^[\w-]+(\.[\w-]+)+(:\d+)?([/?#]|$)/.test(typed)))
  );
}

export function webAddress(input: string, engine: BrowserSearchEngine): string | null {
  const typed = input.trim();
  if (!typed) return null;
  if (!looksLikeAddress(typed)) return browserSearchUrl(typed, browserSearchEngine(engine));
  const local = /^(localhost|127\.0\.0\.1)(:|\/|$)/i.test(typed);
  try {
    const url = new URL(
      /^https?:\/\//i.test(typed) ? typed : `${local ? "http" : "https"}://${typed}`,
    );
    return url.username || url.password ? null : url.href;
  } catch {
    return browserSearchUrl(typed, browserSearchEngine(engine));
  }
}

export function shownAddress(url: string): string {
  try {
    const { host, pathname, search, hash } = new URL(url);
    return `${host.replace(/^www\./, "")}${pathname === "/" && !search && !hash ? "" : pathname}${search}${hash}`;
  } catch {
    return url;
  }
}

/** A secure page's site alone. Any other page keeps its full address. */
export function hostAddress(url: string): string {
  return url.startsWith("https:") ? new URL(url).host.replace(/^www\./, "") : url;
}
