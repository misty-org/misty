import { AgentBrowser } from "@/features/agents/agent-browser/AgentBrowser";
import {
  isBrowserOpen,
  useAgentBrowser,
} from "@/features/agents/agent-browser/agentBrowserStore";
import { useBrowserLog } from "@/features/agents/browser-log/browserLogStore";
import { chatKey } from "@/features/agents/conversations/state/draftChat";
import { PersonBrowser } from "@/features/browser/PersonBrowser";

/** The person's own tabs, or the pages this chat's agents have open. */
export default function BrowserPane({ conversationId }: { conversationId: string }) {
  const chat = chatKey(conversationId);
  const agents = useAgentBrowser((state) => isBrowserOpen(state.chats[chat]));
  const log = useBrowserLog((state) => Boolean(state.chats[chat]));
  return agents || log ? <AgentBrowser key={chat} conversationId={chat} /> : <PersonBrowser />;
}
