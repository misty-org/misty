import { PanelRight } from "lucide-react";
import { IconButton } from "@misty-ui/desktop";
import { useAgentAccountId } from "@/features/agents";
import { usePageAgents } from "./pageAgentsStore";
import type { AgentsPage } from "./pageWorkspace";

/** Shows or hides the agents beside a page. */
export function PageAgentsButton({ page }: { page: AgentsPage }) {
  const { open, toggle } = usePageAgents(page, useAgentAccountId());
  return (
    <IconButton label={open ? "Hide agents" : "Agents"} aria-pressed={open} onClick={toggle}>
      <PanelRight />
    </IconButton>
  );
}
