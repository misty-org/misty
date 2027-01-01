import { create } from "zustand";

/** The agent's page on screen: what it is called and where it is. */
export interface OpenAgentPage {
  tabId: string;
  /** Chromium's page. Empty while it sleeps. */
  view: string;
  title: string;
  site: string;
}

/**
 * Which chat's pages the Browser page shows in place of the person's own tab. The person picks one there, or asks for it,
 * and a press on one of their own tabs goes back to it. An agent that opens a page changes nothing here.
 */
export const useAgentPages = create<{
  chat: string | null;
  open: OpenAgentPage | null;
  /** The Browser page is on screen in this window. */
  onScreen: boolean;
}>(() => ({ chat: null, open: null, onScreen: false }));

export const showAgentPages = (chat: string) => useAgentPages.setState({ chat });

export function leaveAgentPages() {
  if (useAgentPages.getState().chat) useAgentPages.setState({ chat: null, open: null });
}
