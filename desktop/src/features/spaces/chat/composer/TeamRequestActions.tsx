import { WorkbenchMentionActions } from "@misty/ui";
import type { SpaceMember } from "@/features/spaces/api/dto/entities";
import { teamHandoff } from "@/features/spaces/chat/chat_agent_ports";
import { mentionedAgents } from "@/features/spaces/chat/mentioned_agents";
import {
  buildMessageSpans,
  type MentionableAgent,
} from "@/features/spaces/chat/use_space_message_spans_store";

export interface TeamComposerContext {
  sender: string;
  spaceId: string;
  conversationId: string;
  channelName: string;
  members: SpaceMember[];
  roles: readonly { id: string; name: string }[];
  agents: readonly MentionableAgent[];
}
export function TeamRequestActions({
  context,
  text,
  threadId,
}: {
  context?: TeamComposerContext;
  text: string;
  threadId?: string;
}) {
  const open = teamHandoff.maybe();
  if (!open || !context || !text.includes("@")) return null;
  const { members, roles, agents, ...destination } = context;
  const mentioned = mentionedAgents(buildMessageSpans(text, members, agents, roles), agents);
  return (
    <WorkbenchMentionActions
      agents={mentioned.map((a) => ({ id: a.agent_id, name: a.agent_name }))}
      onOpen={(id) => {
        const agent = mentioned.find((a) => a.agent_id === id);
        if (agent) open({ ...destination, text, threadId, agent });
      }}
    />
  );
}
