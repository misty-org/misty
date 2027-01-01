import { invoke } from "@tauri-apps/api/core";
import type { OpenPage } from "@misty/agent-kit/runs/openPage";
import { useAgentPages } from "./agentPages";
import { tabName, useBrowserTabs, webTab } from "./browserTabs";
import { livePage, pageScope } from "./webPages";

interface PageText {
  url: string;
  title: string;
  text: string;
  truncated: boolean;
  signIn: boolean;
}

const openTab = () => webTab(useBrowserTabs.getState().active);

export function useOpenWebPage(): string {
  const agents = useAgentPages((state) => state.open);
  const own = useBrowserTabs((state) => {
    const tab = state.tabs.find(({ id }) => id === state.active);
    if (!tab) return "No tab open";
    if (tab.private) return "Private tab, not shared";
    return tabName(tab);
  });
  return agents ? agents.title : own;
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
  const agents = useAgentPages.getState().open;
  // Its address can hold a sign-in's secrets, so the agent reads the page with its own tools, which check that.
  if (agents)
    return page(
      [
        { label: "Open tab", value: agents.title },
        { label: "Website", value: agents.site },
        { label: "Opened by", value: "An agent, with browser_open" },
        { label: "tabId", value: agents.tabId },
      ],
      { site: agents.site },
    );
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
  let image: OpenPage["image"];
  if (view && !read.signIn) {
    const shot = await invoke<{ dataUrl?: string; pngBase64?: string } | string>(
      "browser_webview_picture",
      { request: { id: view } },
    ).catch(() => undefined);
    if (typeof shot === "string" && shot) {
      const dataUrl = shot.startsWith("data:") ? shot : `data:image/png;base64,${shot}`;
      const mimeType = dataUrl.startsWith("data:image/jpeg") ? "image/jpeg" : "image/png";
      image = { mimeType, dataUrl };
    } else if (shot && typeof shot === "object") {
      const raw = shot.dataUrl || (shot.pngBase64 ? `data:image/png;base64,${shot.pngBase64}` : "");
      if (raw) {
        const mimeType = raw.startsWith("data:image/jpeg") ? "image/jpeg" : "image/png";
        image = { mimeType, dataUrl: raw };
      }
    }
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
    { site: siteOf(read.url), text: read.text, ...(image ? { image } : {}) },
  );
}
