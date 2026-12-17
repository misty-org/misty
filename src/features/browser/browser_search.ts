// Adapted from Orca shared/browser/navigation/browser-url.ts (Lovecast Inc., MIT)
// and T3 packages/shared/src/preview.ts (T3 Tools Inc., see NOTICE).
const engines = {
  google: { label: "Google", url: "https://www.google.com/search?q=" },
  bing: { label: "Bing", url: "https://www.bing.com/search?q=" },
  brave: { label: "Brave Search", url: "https://search.brave.com/search?q=" },
  kagi: { label: "Kagi", url: "https://kagi.com/search?q=" },
  ecosia: { label: "Ecosia", url: "https://www.ecosia.org/search?q=" },
} as const;
export type BrowserSearchEngine = keyof typeof engines;
export const browserSearchOptions = Object.entries(engines).map(([value, { label }]) => ({
  value,
  label,
}));

// Keep the desktop's original default. Only literal, built-in HTTPS endpoints
// can receive a query, never a URL or session token stored in device settings.
export const browserSearchEngine = (value: unknown): BrowserSearchEngine =>
  typeof value === "string" && Object.hasOwn(engines, value)
    ? (value as BrowserSearchEngine)
    : "google";
export const browserSearchName = (engine: BrowserSearchEngine) => engines[engine].label;
export function browserSearchUrl(query: string, engine: BrowserSearchEngine) {
  try {
    return engines[browserSearchEngine(engine)].url + encodeURIComponent(query);
  } catch {
    // A partial surrogate pair in pasted text is not a valid search.
    return null;
  }
}
