import { newLocalConversation } from "../conversations/state/local_conversation";
import { useMistyStore } from "../conversations/state/use_misty_store";
import { usePersonalAgentsStore } from "../personal/personal_agents_store";
import { handOff } from "../tutor/cursor/tutor_handoff";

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
  const started = await handOff({
    agent,
    instruction: input.instruction,
    key: `task-${crypto.randomUUID()}`,
    turn: Date.now(),
    interactionMode: "auto",
    screens: [],
    conversationId: thread.id,
  });
  return started.conversationId;
}
