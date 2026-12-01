import { newLocalConversation } from "../conversations/state/local_conversation";
import { useMistyStore } from "../conversations/state/use_misty_store";
import { usePersonalAgentsStore } from "../personal/personal_agents_store";
import { projectWithPlace } from "../projects/project_place";
import { useChatFolders } from "../shared-folders/chat_folder";
import { handOff } from "../tutor/cursor/tutor_handoff";

export async function startTaskThread(input: {
  agentId: string;
  title: string;
  instruction: string;
  project?: { spaceId: string; projectId: string; task: string };
}): Promise<string> {
  const agent = usePersonalAgentsStore.getState().agents.find((item) => item.id === input.agentId);
  if (!agent) throw new Error("That agent isn't set up on this computer.");
  const place = input.project
    ? await projectWithPlace(input.project.spaceId, input.project.projectId)
    : null;
  if (input.project && !place) return "";
  const thread = newLocalConversation(input.title, undefined, agent.id);
  useMistyStore.setState((state) => ({
    conversations: [thread, ...state.conversations.filter((chat) => chat.id !== thread.id)],
  }));
  if (place && input.project)
    await useChatFolders.getState().useProject(thread.id, {
      spaceId: place.spaceId,
      projectId: place.id,
      repo: place.repo,
      key: place.key,
      name: place.name,
      task: input.project.task,
    });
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
