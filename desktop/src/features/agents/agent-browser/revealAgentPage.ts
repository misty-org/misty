import { showAgentPages, useAgentPages } from "@features/browser";
import { useSessionRegistry } from "@features/agents/sessions";
import { isPageWorkspace } from "@features/agents/page-agents/pageWorkspace";
import { useAgentBrowserPip, type AgentBrowserPipTarget } from "./agentBrowserPipStore";

/** A chat without a toolkit of its own, such as Buddy's. Its pages show on the Browser page. */
export const showsOnBrowserPage = (conversationId: string) =>
  isPageWorkspace(useSessionRegistry.getState().sessionsById[conversationId]?.workspaceId);

const revealed = new Map<string, string>();

/**
 * Brings the first page an agent opens in a run to where the person is: on the Browser page when that is on screen,
 * and floating over any other one. The rest of the run leaves alone what they chose to look at since.
 */
export function revealAgentPage(target: AgentBrowserPipTarget & { runId: string }) {
  const { conversationId, runId } = target;
  if (!showsOnBrowserPage(conversationId) || revealed.get(conversationId) === runId) return;
  revealed.set(conversationId, runId);
  showAgentPages(conversationId);
  if (!useAgentPages.getState().onScreen) useAgentBrowserPip.getState().open(target);
}
