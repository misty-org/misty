import { AgentBrowser } from "@/features/agents/agent-browser/AgentBrowser";
import { chatKey } from "@/features/agents/conversations/state/draft_chat";

export default function BrowserPane({ conversationId }: { conversationId: string }) {
  const chat = chatKey(conversationId);
  return <AgentBrowser key={chat} conversationId={chat} />;
}
