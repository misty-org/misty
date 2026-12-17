import { invoke } from "@tauri-apps/api/core";
import {
  MAX_VIEWS,
  addBrowserTab,
  addPersonView,
  closeAgentBrowser,
  isBrowserOpen,
  setBrowserExpanded,
  showView,
  updateBrowserTab,
  useAgentBrowser,
  type PrivateTabProfile,
} from "@/features/agents/agent-browser/agent_browser_store";
import { agentTab, agentTabsForTask, rememberAgentTab, wakeAgentTab } from "./agent_tabs";
import { privatePageEligible, privateScope } from "./private_profile";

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

// Orca's terminal/tab-lifecycle/use-terminal-create-actions, adapted to the
// chat's right pane. Opening a split must never evict a worker view, attach
// a person to an agent's run or navigate a remembered address.
export function openBlankBrowserTab(conversationId: string) {
  const chat = useAgentBrowser.getState().chats[conversationId];
  const existing = chat?.views.find(
    (view) =>
      view.status === "done" &&
      !view.taskId &&
      view.id.startsWith("person-") &&
      view.tabs.every((id) => agentTab(id)?.byPerson && !agentTab(id)?.busy),
  );
  if (!existing && chat && chat.views.length >= MAX_VIEWS) return false;
  const view = existing ?? {
    id: "person-" + crypto.randomUUID(),
    label: "Personal browser",
    taskId: "",
  };
  addPersonTab(conversationId, view, "");
  showView(conversationId, view.id);
  setBrowserExpanded(conversationId, true);
  return true;
}

export function toggleChatBrowser(conversationId: string) {
  const chat = useAgentBrowser.getState().chats[conversationId];
  if (isBrowserOpen(chat)) return closeAgentBrowser(conversationId);
  openChatBrowser(conversationId);
}

export async function navigateShownTab(scopeId: string, url: string): Promise<boolean> {
  const tab = agentTab(scopeId);
  if (!tab || (tab.privateProfile && !privatePageEligible(tab, tab.privateProfile))) return false;
  if (!tab.viewId) return openPersonTab(scopeId, url);
  const previous = tab.url;
  const page = tab.viewId;
  const loading = useAgentBrowser.getState().tabs[scopeId]?.loading;
  tab.url = url;
  updateBrowserTab(scopeId, { url, loading: true });
  try {
    await invoke("browser_webview_navigate", { request: { id: tab.viewId, url } });
    return true;
  } catch {
    if (agentTab(scopeId) === tab && tab.viewId === page && tab.url === url) {
      tab.url = previous;
      updateBrowserTab(scopeId, { url: previous, loading });
    }
    return false;
  }
}

export function addPersonTab(
  conversationId: string,
  view: { id: string; label: string; taskId: string },
  url = DEFAULT_BROWSER_URL,
  privateProfile?: PrivateTabProfile,
) {
  if (
    privateProfile &&
    (view.taskId ||
      !view.id.startsWith("person-") ||
      privateScope(conversationId) !== privateProfile.scope)
  )
    throw Error("Profile changed");
  const sibling = view.taskId ? agentTabsForTask(view.taskId)[0] : undefined;
  const scopeId = `person-${crypto.randomUUID()}`;
  rememberAgentTab({
    scopeId,
    viewId: "",
    taskId: view.taskId,
    runId: sibling?.runId ?? "",
    privateProfile,
    url,
    title: "",
    lastUsed: Date.now(),
    busy: 0,
    byPerson: true,
  });
  addBrowserTab(
    conversationId,
    view,
    { scopeId, url, title: "", viewId: "", privateProfile },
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
