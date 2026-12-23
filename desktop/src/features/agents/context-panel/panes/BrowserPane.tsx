import { AgentBrowser } from "@/features/agents/agent-browser/AgentBrowser";
import { chatKey } from "@/features/agents/conversations/state/draft_chat";

export function browserPaneKey(conversationId: string, tabId?: string) {
  const chat = chatKey(conversationId);
  return tabId && tabId !== "browser" ? `${chat}::${tabId}` : chat;
}

export default function BrowserPane({
  conversationId,
  tabId,
}: {
  conversationId: string;
  tabId?: string;
}) {
  const scope = browserPaneKey(conversationId, tabId);
  return <AgentBrowser key={scope} conversationId={scope} />;
}
