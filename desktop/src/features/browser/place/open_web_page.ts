import { invoke } from "@tauri-apps/api/core";
import type { OpenPage } from "@misty/work/runs/open_page";
import { tabName, useBrowserTabs, webTab } from "./browser_tabs";
import { livePage, pageScope } from "./web_pages";

interface PageText {
  url: string;
  title: string;
  text: string;
  truncated: boolean;
  signIn: boolean;
}

const openTab = () => webTab(useBrowserTabs.getState().active);

export function useOpenWebPage(): string {
  return useBrowserTabs((state) => {
    const tab = state.tabs.find(({ id }) => id === state.active);
    if (!tab) return "No tab open";
    if (tab.private) return "Private tab, not shared";
    return tabName(tab);
  });
}

const siteOf = (url: string) => {
  try {
    return new URL(url).hostname;
  } catch {
    return "";
  }
};

/** The open tab and what it says. Nothing of a private tab but that it is one. */
export async function readOpenWebPage(): Promise<OpenPage> {
  const page = (facts: OpenPage["facts"], more?: Partial<OpenPage>): OpenPage => ({
    name: "Browser",
    facts,
    ...more,
  });
  const tab = openTab();
  if (!tab?.url) return page([{ label: "Open tab", value: "None yet" }]);
  if (tab.private)
    return page([
      { label: "Open tab", value: "A private tab. The person keeps it to themselves." },
    ]);
  const view = livePage(tab.id)?.view;
  const read = view
    ? await invoke<PageText>("browser_page_text", {
        request: { id: view, scopeId: pageScope(view) },
      }).catch(() => undefined)
    : undefined;
  if (!read) {
    // The address can hold a sign-in's secrets, and nobody could check that it doesn't.
    const site = siteOf(tab.url);
    return page(
      [
        { label: "Open tab", value: tab.title || site },
        { label: "Website", value: site },
        { label: "Its text", value: "Couldn't be read just now" },
      ],
      { site },
    );
  }
  return page(
    [
      { label: "Open tab", value: read.title || siteOf(read.url) },
      { label: "Address", value: read.url },
      ...(read.signIn
        ? [{ label: "Its text", value: "Not shared, because the page asks someone to sign in" }]
        : []),
      ...(read.truncated ? [{ label: "Its text", value: "Only the first part is below" }] : []),
    ],
    { site: siteOf(read.url), text: read.text },
  );
}
