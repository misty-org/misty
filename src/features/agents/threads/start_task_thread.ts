import { newLocalConversation } from "@/features/agents/conversations/state/local_conversation";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { usePersonalAgentsStore } from "@/features/agents/personal/personal_agents_store";

export async function startTaskThread(input: {
  agentId: string;
  title: string;
  instruction: string;
}): Promise<string> {
  const agent = usePersonalAgentsStore.getState().agents.find((item) => item.id === input.agentId);
  if (!agent) throw new Error("That agent isn't set up on this computer.");
  const thread = newLocalConversation(input.title, undefined, agent.id);
  useMistyStore.setState((state) => ({
    conversations: [thread, ...state.conversations.filter((chat) => chat.id !== thread.id)],
  }));
  const before = useMistyStore.getState();
  const restore = { agent: before.selectedAgentId, active: before.activeConversationId };
  useMistyStore.setState({ selectedAgentId: agent.id });
  try {
    await useMistyStore.getState().submitAnswer(
      input.instruction,
      [],
      undefined,
      [],
      { conversationId: thread.id, context: [] },
      {
        executionMode: "user",
        idempotencyKey: `task-${crypto.randomUUID()}`,
      },
    );
  } finally {
    if (useMistyStore.getState().accountId === before.accountId)
      useMistyStore.setState({
        selectedAgentId: restore.agent,
        activeConversationId: restore.active,
      });
  }
  const after = useMistyStore.getState();
  if (after.error) throw new Error(after.error);
  if (!after.invocationId || after.invocationConversationId !== thread.id)
    throw new Error(`${agent.name} couldn't start this. Try again in a moment.`);
  return thread.id;
}
