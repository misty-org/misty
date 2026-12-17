import { notify } from "@misty/ui";
import { readAPISessionGeneration } from "@/api/client/session";
import { spaceWindow } from "@/features/app-windows";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";
import { spacesGateway } from "@/features/agents/spaces-gateway/spaces_gateway";
import { agentThreadPath } from "@/features/agents/channel-threads/thread_route";

// Opening an agent without a project must never create a public channel or run a turn.
export function offerPrivateChannel(agentId: string, open: (route: string) => void): boolean {
  const spaceId = spaceWindow().spaceId;
  const account = agentAccountId();
  const session = readAPISessionGeneration();
  const gateway = spacesGateway.maybe();
  if (!spaceId || !account || !gateway) return false;
  const available = () => {
    const state = usePersonalAgentsStore.getState();
    if (
      readAPISessionGeneration() !== session ||
      agentAccountId() !== account ||
      state.accountId !== account ||
      spaceWindow().spaceId !== spaceId ||
      !gateway.canCreatePrivateChannel(spaceId)
    )
      return;
    return state.agents.find(
      (agent) =>
        agent.id === agentId &&
        agent.space_id === spaceId &&
        agent.owner_user_id === account &&
        agent.enabled &&
        agent.revision &&
        !agent.system_managed &&
        !agent.project_id,
    );
  };
  const agent = available();
  if (!agent) return false;
  let creating = false;
  const create = async () => {
    const current = available();
    if (!current || creating) return;
    creating = true;
    try {
      const channel = await gateway.createConversation(spaceId, current.name.slice(0, 80), {
        kind: "agent",
        audience: "single",
        agentId,
        categoryId: null,
      });
      if (available()) open(agentThreadPath(spaceId, channel.id));
    } catch {
      if (available())
        notify({ message: "Couldn’t create the private channel. Try again.", tone: "error" });
    }
  };
  notify({
    id: "private-channel-" + agentId,
    message: `${agent.name} has no open channel.`,
    action: { label: "Create private channel", onSelect: () => void create() },
  });
  return true;
}
