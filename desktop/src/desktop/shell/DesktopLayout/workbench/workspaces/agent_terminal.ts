import { hostsTool, openTool } from "@/features/agents/tool_host";

/**
 * Brings up the running agent's terminal where the page keeps it in a block of its own (the
 * Editor). In Work the agent's terminal is its tab, so there is nothing to bring up.
 */
export function showAgentTerminal() {
  if (hostsTool("terminal")) openTool("terminal");
}
