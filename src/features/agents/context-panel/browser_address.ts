// Address classification adapted from Orca shared/browser/navigation/browser-url.ts.
// Copyright (c) 2026 Lovecast Inc., MIT, see NOTICE.
import { browserSearchUrl, type BrowserSearchEngine } from "@/features/browser/browser_search";

function webAddress(input: string): string | null {
  try {
    const url = new URL(input);
    if (!["http:", "https:"].includes(url.protocol) || url.username || url.password) return null;
    return url.href;
  } catch {
    return null;
  }
}

export function browserAddress(
  input: string,
  engine: BrowserSearchEngine = "google",
): string | null {
  const typed = input.trim();
  if (!typed) return null;
  if (/^https?:\/\//i.test(typed)) return webAddress(typed);
  // Never send a local development address or a malformed port to search.
  if (/^(?:(?:[\w-]+\.)*localhost|127\.0\.0\.1|\[::1\])(?=[:/?#]|$)/i.test(typed))
    return webAddress(`http://${typed}`);
  // Do not send typed intranet paths, IP literals or malformed domain ports to a search service.
  if (/^(?:127(?:\.\d+){1,3}|0\.0\.0\.0|\[[0-9a-f:.]+\])(?=[:/?#]|$)/i.test(typed))
    return webAddress((/^127\.|^0\.|^\[::1\]/i.test(typed) ? "http://" : "https://") + typed);
  if (
    /^(?=[a-z0-9-]{0,62}[a-z])[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?(?:\/.*|\?[^\s]+|#[^\s]+)$/i.test(
      typed,
    )
  )
    return webAddress("https://" + typed);
  if (/^(?:[\w-]+\.)+[\w-]+[:/?#]/.test(typed)) return webAddress("https://" + typed);
  if (/^(?:file:|[a-z]:[\\/]|\/|~\/|[.]{1,2}\/|\\)/i.test(typed)) return null;
  const looksLikeHost = !/\s/.test(typed) && /^[\w-]+(\.[\w-]+)+(:\d+)?([/?#]|$)/.test(typed);
  if (looksLikeHost) return webAddress(`https://${typed}`);
  return browserSearchUrl(typed, engine);
}
