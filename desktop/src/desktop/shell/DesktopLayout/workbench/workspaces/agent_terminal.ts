import { useSidePanel } from "@/features/agents";
import { openTool } from "@/features/agents/tool_host";

/** Brings up the running agent's terminal: in Work's Toolkit, or in the Editor's own block. */
export function showAgentTerminal() {
  useSidePanel.getState().open("terminal");
  openTool("terminal");
}
