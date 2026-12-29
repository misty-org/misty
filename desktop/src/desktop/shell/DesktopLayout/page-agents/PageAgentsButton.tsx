import { PanelRight } from "lucide-react";
import { IconButton } from "@misty/ui";
import { useAgentAccountId } from "@/features/agents";
import { usePageAgents } from "./page_agents_store";
import type { AgentsPage } from "./page_workspace";

/** Shows or hides the agents beside a page. */
export function PageAgentsButton({ page }: { page: AgentsPage }) {
  const { open, toggle } = usePageAgents(page, useAgentAccountId());
  return (
    <IconButton label={open ? "Hide agents" : "Agents"} aria-pressed={open} onClick={toggle}>
      <PanelRight />
    </IconButton>
  );
}
