import { useEffect, useMemo, useRef, useState } from "react";
import { ChannelMessage, ChannelMessageText, ErrorState, PaneLoading } from "@misty/ui";
import { spaceRequest } from "@/features/spaces/api/api";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import { ChatAgentAvatar, ChatAvatar } from "@/features/spaces/chat/components/ChatAvatar";
import { Span } from "@/features/spaces/chat/components/ChatMessageParts";
import { useMemberAvatarUrls } from "@/features/spaces/chat/components/ChatDisplay";
import { isAgentAuthoredMessage } from "@/features/spaces/chat/components/message_text";

const time = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });
const fullDateTime = new Intl.DateTimeFormat(undefined, {
  dateStyle: "full",
  timeStyle: "short",
});

type Around = { key: string; messages?: SpaceMessage[]; failed?: boolean };

/**
 * A message where it was said, to read only: the messages before and after it in its channel or
 * thread, the found one centered, with no tools, reactions to add or composer.
 */
export function MessageContextPreview({
  spaceId,
  messageId,
}: {
  spaceId: string;
  messageId: string;
}) {
  const key = `${spaceId}:${messageId}`;
  const [around, setAround] = useState<Around>({ key: "" });
  const [attempt, setAttempt] = useState(0);
  const found = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const controller = new AbortController();
    spaceRequest<{ messages: SpaceMessage[] }>(
      `/spaces/${encodeURIComponent(spaceId)}/messages/${encodeURIComponent(messageId)}/around?each=8`,
      { signal: controller.signal },
    ).then(
      (result) => setAround({ key, messages: result.messages ?? [] }),
      () => !controller.signal.aborted && setAround({ key, failed: true }),
    );
    return () => controller.abort();
  }, [key, spaceId, messageId, attempt]);
  const messages = useMemo(
    () => (around.key === key ? (around.messages ?? []) : []),
    [around, key],
  );
  const avatars = useMemberAvatarUrls(spaceId, messages);
  useEffect(() => {
    found.current?.scrollIntoView({ block: "center" });
  }, [messages]);
  if (around.key === key && around.failed)
    return (
      <ErrorState
        inline
        title="This conversation couldn't load"
        action={{ label: "Try again", onClick: () => setAttempt((value) => value + 1) }}
      />
    );
  if (around.key !== key) return <PaneLoading label="Opening the conversation" />;
  return (
    <div className="-mx-6 flex min-h-0 flex-1 flex-col overflow-y-auto py-2">
      {messages.map((message, index) => {
        const previous = messages[index - 1];
        const grouped =
          Boolean(previous) &&
          previous.sender_user_id === message.sender_user_id &&
          previous.sender_name === message.sender_name &&
          Date.parse(message.created_at) - Date.parse(previous.created_at) < 5 * 60_000 &&
          message.id !== messageId;
        const at = new Date(message.created_at);
        return (
          <div key={message.id} ref={message.id === messageId ? found : undefined}>
            <ChannelMessage
              name={message.sender_name}
              grouped={grouped}
              editing={message.id === messageId}
              avatar={
                isAgentAuthoredMessage(message) ? (
                  <ChatAgentAvatar
                    agentId={message.sender_agent_id}
                    name={message.sender_name}
                    size="lg"
                  />
                ) : (
                  <ChatAvatar
                    id={message.sender_user_id || message.sender_name}
                    name={message.sender_name}
                    src={avatars.get(message.sender_user_id) || undefined}
                    size="lg"
                  />
                )
              }
              time={time.format(at)}
              shortTime={time.format(at)}
              timeFull={fullDateTime.format(at)}
              dateTime={message.created_at}
            >
              <ChannelMessageText>
                {message.content.map((span, spanIndex) => (
                  <Span key={spanIndex} span={span} plainMentions={false} />
                ))}
              </ChannelMessageText>
            </ChannelMessage>
          </div>
        );
      })}
    </div>
  );
}
