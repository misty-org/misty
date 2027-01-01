import { globalPagePath } from "@app/shell/shellModes";
import { leaveAgentPages, showAgentPages, useAgentPages } from "@features/browser";
import { useSidePanel } from "@features/agents/context-panel/sidePanelStore";
import { chatKey } from "@features/agents/conversations/state/draftChat";
import { isPageWorkspace } from "@features/agents/page-agents/pageWorkspace";
import { useSessionRegistry } from "@features/agents/sessions";
import { requestOpenRoute } from "@shared/lib/openRoute";
import { useAgentBrowserPip, type FloatingPage } from "./agentBrowserPipStore";
import { setBrowserExpanded, showView, showViewTab, viewOfTab } from "./agentBrowserStore";

/** A chat without a toolkit of its own, such as Buddy's. Its pages show on the Browser page. */
const showsOnBrowserPage = (conversationId: string) =>
  isPageWorkspace(useSessionRegistry.getState().sessionsById[conversationId]?.workspaceId);

const onScreen = (conversationId: string) =>
  Boolean(useAgentBrowserPip.getState().shown[conversationId]);

function choose({ conversationId, scope }: FloatingPage): boolean {
  const view = viewOfTab(scope)?.view;
  if (!view) return false;
  showView(conversationId, view.id);
  showViewTab(conversationId, view.id, scope);
  return true;
}

function toBrowserPage(conversationId: string, go: boolean) {
  showAgentPages(conversationId);
  if (go && !useAgentPages.getState().onScreen) requestOpenRoute(globalPagePath("browser"));
}

/** The person opens a page in full: in its chat's toolkit, or on the Browser page for a chat without one. */
export function openAgentPage(page: FloatingPage) {
  const { conversationId } = page;
  if (!choose(page)) return;
  if (showsOnBrowserPage(conversationId)) return toBrowserPage(conversationId, true);
  setBrowserExpanded(conversationId, true);
  useSidePanel.getState().open("browser");
  if (!onScreen(conversationId))
    requestOpenRoute(
      `${globalPagePath("workbench")}?${new URLSearchParams({ thread: conversationId })}`,
    );
}

/** The person takes a page out of the pane it is in, to float over their work. */
export function floatAgentPage(page: FloatingPage) {
  useAgentBrowserPip.getState().pin(page);
  setBrowserExpanded(page.conversationId, false);
  if (useAgentPages.getState().chat === page.conversationId) leaveAgentPages();
}

/** An agent was asked to show its page. */
export interface ShowAgentPage {
  tabId: string;
  viewId: string;
  conversationId: string;
  runId: string;
  url: string;
  place: "chat" | "browser" | "float";
}

/**
 * Shows a page where the agent was told to. Only the window with the chat on screen changes what the person sees. In
 * every other one the page is the one that shows when they go there.
 */
export function noteShowAgentPage({ tabId, conversationId, place }: ShowAgentPage) {
  const page = { conversationId: chatKey(conversationId), scope: tabId };
  const here = onScreen(page.conversationId);
  if (place === "float") {
    if (viewOfTab(tabId) && (here || document.hasFocus())) useAgentBrowserPip.getState().pin(page);
    return;
  }
  if (!choose(page)) return;
  if (place === "browser" || showsOnBrowserPage(page.conversationId)) {
    const elsewhere = !here && useAgentPages.getState().onScreen && !document.hasFocus();
    return elsewhere ? undefined : toBrowserPage(page.conversationId, here);
  }
  setBrowserExpanded(page.conversationId, true);
  if (here) useSidePanel.getState().open("browser");
}
