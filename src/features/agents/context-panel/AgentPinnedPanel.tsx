import { PinOff } from "lucide-react";
import { Button, ChannelMessage, ChannelMessageText, EmptyState, IconButton } from "@misty/ui";
import type { AgentProfile } from "@/shared/schemas";
import { AgentAvatar } from "@/features/agents/personal/AgentAvatar";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";
import { messageStamp, useYou, YouFace } from "@/features/agents/conversations/view/AgentChatFaces";
import { toggleMessagePin } from "@/features/agents/conversations/view/agent_message_marks";

const noMessages: GlobalAiMessage[] = [];

function jumpTo(messageId: string) {
  document
    .querySelector(`[data-message-id="${CSS.escape(messageId)}"]`)
    ?.scrollIntoView({ block: "center", behavior: "smooth" });
}

export function AgentPinnedPanel(props: { conversationId: string; agent: AgentProfile }) {
  const you = useYou();
  const messages = useMistyStore(
    (state) =>
      state.conversations.find((conversation) => conversation.id === props.conversationId)
        ?.messages ?? noMessages,
  );
  const pinned = messages
    .filter((message) => message.pinnedAt)
    .sort((a, b) => (a.pinnedAt ?? "").localeCompare(b.pinnedAt ?? ""));
  if (!pinned.length) return <EmptyState inline title="Nothing pinned yet" />;
  return (
    <section
      aria-label="Pinned messages"
      className="misty-scrollbar-flush misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto pt-4 pb-4"
    >
      {pinned.map((message) => {
        const mine = message.role === "user";
        const stamp = messageStamp(message.createdAt);
        return (
          <ChannelMessage
            key={message.id}
            name={mine ? you.name : props.agent.name}
            avatar={mine ? <YouFace you={you} /> : <AgentAvatar agent={props.agent} />}
            time={stamp.time}
            timeFull={stamp.full}
            dateTime={message.createdAt}
            tools={
              <>
                <Button size="sm" variant="quiet" onClick={() => jumpTo(message.id)}>
                  Jump
                </Button>
                <IconButton
                  label="Unpin message"
                  onClick={() => toggleMessagePin(props.conversationId, message.id)}
                >
                  <PinOff />
                </IconButton>
              </>
            }
          >
            <ChannelMessageText>{message.content.trim()}</ChannelMessageText>
          </ChannelMessage>
        );
      })}
    </section>
  );
}
