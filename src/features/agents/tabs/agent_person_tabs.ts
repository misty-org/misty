import { invoke } from "@tauri-apps/api/core";
import {
  addBrowserTab,
  addPersonView,
  closeAgentBrowser,
  isBrowserOpen,
  setBrowserExpanded,
  showView,
  updateBrowserTab,
  useAgentBrowser,
} from "@/features/agents/agent-browser/agent_browser_store";
import { agentTab, agentTabsForTask, rememberAgentTab, wakeAgentTab } from "./agent_tabs";

export const DEFAULT_BROWSER_URL = "https://www.google.com";

export function openChatBrowser(conversationId: string) {
  const chat = useAgentBrowser.getState().chats[conversationId];
  if (isBrowserOpen(chat)) return;
  const withTabs = chat?.views.find((view) => view.tabs.length > 0);
  if (withTabs) {
    if (!chat?.views.some((view) => view.id === chat.shownView && view.tabs.length > 0)) {
      showView(conversationId, withTabs.id);
    }
    setBrowserExpanded(conversationId, true);
    return;
  }
  const scopeId = `person-${crypto.randomUUID()}`;
  rememberAgentTab({
    scopeId,
    viewId: "",
    taskId: "",
    runId: "",
    url: DEFAULT_BROWSER_URL,
    title: "",
    lastUsed: Date.now(),
    busy: 0,
    byPerson: true,
  });
  addPersonView(conversationId, { scopeId, url: DEFAULT_BROWSER_URL, title: "", viewId: "" });
}

export function toggleChatBrowser(conversationId: string) {
  const chat = useAgentBrowser.getState().chats[conversationId];
  if (isBrowserOpen(chat)) return closeAgentBrowser(conversationId);
  openChatBrowser(conversationId);
}

export async function navigateShownTab(scopeId: string, url: string): Promise<boolean> {
  const tab = agentTab(scopeId);
  if (!tab) return false;
  if (!tab.viewId) return openPersonTab(scopeId, url);
  tab.url = url;
  updateBrowserTab(scopeId, { url });
  try {
    await invoke("browser_webview_navigate", { request: { id: tab.viewId, url } });
    return true;
  } catch {
    return false;
  }
}

export function addPersonTab(
  conversationId: string,
  view: { id: string; label: string; taskId: string },
) {
  const sibling = view.taskId ? agentTabsForTask(view.taskId)[0] : undefined;
  const scopeId = `person-${crypto.randomUUID()}`;
  rememberAgentTab({
    scopeId,
    viewId: "",
    taskId: view.taskId,
    runId: sibling?.runId ?? "",
    url: DEFAULT_BROWSER_URL,
    title: "",
    lastUsed: Date.now(),
    busy: 0,
    byPerson: true,
  });
  addBrowserTab(
    conversationId,
    view,
    { scopeId, url: DEFAULT_BROWSER_URL, title: "", viewId: "" },
    "done",
  );
  return scopeId;
}

export function openPersonTab(scopeId: string, url: string) {
  const tab = agentTab(scopeId);
  if (!tab) return Promise.resolve(false);
  tab.url = url;
  updateBrowserTab(scopeId, { url });
  return wakeAgentTab(scopeId);
}
