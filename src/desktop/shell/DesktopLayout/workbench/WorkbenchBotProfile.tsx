import { WorkbenchBotRow } from "@misty/ui";
import { AgentAvatar, engineDisplayName } from "@/features/agents";
import type { AgentProfile } from "@/shared/schemas";

/** Same layout as a bot with sessions, retaining the sidebar's own pin and settings menus. */
export function WorkbenchBotProfile({ agent }: { agent: AgentProfile }) {
  return (
    <WorkbenchBotRow
      name={agent.name}
      avatar={<AgentAvatar agent={agent} size="sm" />}
      line={
        agent.description?.trim() || (agent.engine ? engineDisplayName(agent.engine) : undefined)
      }
    />
  );
}
