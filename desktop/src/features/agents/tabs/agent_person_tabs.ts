import {
  isBrowserOpen,
  setBrowserExpanded,
  showView,
  useAgentBrowser,
} from "@/features/agents/agent-browser/agent_browser_store";
import { openPersonAgentTab } from "./agent_tabs";

/** Shows this chat's browser, spawning a Chrome CEF tab immediately if none exist yet. */
export function openChatBrowser(conversationId: string, url?: string) {
  const chat = useAgentBrowser.getState().chats[conversationId];
  if (chat && isBrowserOpen(chat)) return;
  const withTabs = chat?.views.find((view) => view.tabs.length > 0);
  if (!withTabs) {
    openPersonAgentTab(conversationId, url);
    setBrowserExpanded(conversationId, true);
    return;
  }
  if (!chat?.views.some((view) => view.id === chat.shownView && view.tabs.length > 0))
    showView(conversationId, withTabs.id);
  setBrowserExpanded(conversationId, true);
}
