import { AgentBrowser } from "@/features/agents/agent-browser/AgentBrowser";
import {
  isBrowserOpen,
  useAgentBrowser,
} from "@/features/agents/agent-browser/agent_browser_store";
import { useBrowserLog } from "@/features/agents/browser-log/browser_log_store";
import { chatKey } from "@/features/agents/conversations/state/draft_chat";
import { PersonBrowser } from "@/features/browser/PersonBrowser";

/** The person's own tabs, or the pages this chat's agents have open. */
export default function BrowserPane({ conversationId }: { conversationId: string }) {
  const chat = chatKey(conversationId);
  const agents = useAgentBrowser((state) => isBrowserOpen(state.chats[chat]));
  const log = useBrowserLog((state) => Boolean(state.chats[chat]));
  return agents || log ? <AgentBrowser key={chat} conversationId={chat} /> : <PersonBrowser />;
}
