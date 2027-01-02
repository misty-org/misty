import { invoke } from "@api/native/invoke";
import { hasTauriInternals } from "@shared/platform/tauri";

export interface DiscoveredBrowserProfile {
  id: string;
  browser: string;
  browserLabel: string;
  profileName: string;
  hasBookmarks: boolean;
  hasExtensions: boolean;
  hasHistory: boolean;
}

export interface ImportedBrowserBookmark {
  title: string;
  url: string;
  folder: string;
}

export interface ImportedBrowserExtension {
  id: string;
  name: string;
  version: string;
}

export interface ImportedBrowserHistoryItem {
  title: string;
  url: string;
  visitCount: number;
}

export interface BrowserProfileDataResponse {
  profileId: string;
  browser: string;
  bookmarks: ImportedBrowserBookmark[];
  extensions: ImportedBrowserExtension[];
  history: ImportedBrowserHistoryItem[];
}

/** Parses standard Netscape HTML bookmark export files (Chrome, Safari, Firefox, Edge). */
export function parseNetscapeBookmarksHtml(html: string): ImportedBrowserBookmark[] {
  const out: ImportedBrowserBookmark[] = [];
  const folderStack: string[] = [];
  const tokens =
    html.match(/<\/?dl\b[^>]*>|<h3\b[^>]*>[\s\S]*?<\/h3>|<a\b[^>]*>[\s\S]*?<\/a>/gi) ?? [];

  for (const token of tokens) {
    if (/^<\/dl/i.test(token)) {
      folderStack.pop();
      continue;
    }
    const heading = /^<h3\b[^>]*>([\s\S]*?)<\/h3>/i.exec(token);
    if (heading) {
      const name = heading[1]!.replace(/<[^>]+>/g, "").trim();
      if (name) folderStack.push(name);
      continue;
    }
    const link = /^<a\b([^>]*)>([\s\S]*?)<\/a>/i.exec(token);
    if (link) {
      const attrs = link[1]!;
      const hrefMatch = /\bhref=["']([^"']+)["']/i.exec(attrs);
      const url = hrefMatch?.[1]?.trim() ?? "";
      if (!/^https?:\/\//i.test(url)) continue;
      const title = link[2]!.replace(/<[^>]+>/g, "").trim() || url;
      out.push({
        title: title.slice(0, 160),
        url,
        folder: folderStack.join("/"),
      });
    }
  }
  return out;
}

export async function discoverBrowserProfiles(): Promise<DiscoveredBrowserProfile[]> {
  if (!hasTauriInternals()) return [];
  return invoke<DiscoveredBrowserProfile[]>("browser_profile_discover");
}

export async function readBrowserProfileData(
  profileId: string,
): Promise<BrowserProfileDataResponse> {
  if (!hasTauriInternals()) {
    return { profileId, browser: "", bookmarks: [], extensions: [], history: [] };
  }
  return invoke<BrowserProfileDataResponse>("browser_profile_read_data", { profileId });
}
