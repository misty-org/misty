import {
  Button,
  ChannelMessage,
  ChannelReply,
  ClaimCard,
  MessageText,
  ReactionChip,
  SwipeToReply,
  Text,
  ThreadRepliesButton,
} from "@misty-ui/mobile";
import { memo, useMemo } from "react";
import { View } from "react-native";
import { listOf, me, messageLine, useChats, useMessage } from "@/state/chatStore";
import type { Message, MessageFile } from "@/state/chatTypes";
import { Face, authorOf } from "./Face";
import { LinkCards } from "./LinkCards";
import { MessageFiles } from "./MessageFiles";
import { clock } from "./time";

type MessageRowProps = {
  message: Message;
  grouped: boolean;
  /** Being answered or edited, or just jumped to. */
  active: boolean;
  /** Their role's color. */
  nameColor?: string;
  /** The names of the person's own Bots, which a message holds as plain words. */
  bots: readonly string[];
  /** The person's own roles, by ID. */
  myRoles: readonly string[];
  /** Inside a thread, a message has no thread of its own. */
  inThread: boolean;
  onReply: (message: Message) => void;
  onHold: (message: Message) => void;
  onPerson: (id: string) => void;
  onThread: (id: string) => void;
  onJump: (id: string) => void;
  onFile: (message: Message, file: MessageFile) => void;
  onLibrary: (id: string) => void;
};

/** A message as its chat draws it, with what it answers, its reactions and its thread. */
export const MessageRow = memo(function MessageRow({
  message,
  grouped,
  active,
  bots,
  myRoles,
  inThread,
  onReply,
  onHold,
  onPerson,
  onThread,
  onJump,
  onFile,
  onLibrary,
  nameColor,
}: MessageRowProps) {
  const people = useChats((state) => state.people);
  const { react, retry, discard } = useChats.getState();
  const author = useMemo(() => authorOf(message, people), [message, people]);
  const answered = useMessage(message.spaceId, message.replyTo);
  const names = useMemo(
    () => [...new Set([...message.mentions.map((item) => item.name), ...bots])],
    [bots, message.mentions],
  );
  const mentioned =
    message.authorId !== me && message.mentions.some(({ id }) => id && (id === me || myRoles.includes(id)));
  const { reactions, sending } = message;
  const replies = inThread ? 0 : message.replies;
  const key = listOf(message);
  const still = Boolean(sending) || message.bySystem;
  const held = still ? undefined : () => onHold(message);

  if (message.bySystem)
    return (
      <Text size="meta" tone="muted" className="px-6 py-1.5 text-center">
        {message.text}
      </Text>
    );

  const answeredAuthor = answered && authorOf(answered, people);
  const row = (
    <ChannelMessage
      avatar={<Face person={author} />}
      name={author.name}
      nameColor={nameColor}
      time={sending === "sending" ? "Sending" : clock(message.at)}
      spoken={`${author.name}, ${clock(message.at)}. ${messageLine(message)}${message.edited ? ", edited" : ""}${sending === "failed" ? ", not sent" : ""}`}
      grouped={grouped}
      active={active}
      mentioned={mentioned}
      reply={
        message.replyTo && answered !== undefined ? (
          answered && answeredAuthor ? (
            <ChannelReply
              avatar={<Face person={answeredAuthor} size="xs" />}
              name={answeredAuthor.name}
              text={messageLine(answered)}
              onPress={() => onJump(answered.id)}
            />
          ) : (
            <ChannelReply text="The original message was deleted" />
          )
        ) : undefined
      }
      after={
        sending === "failed" ? (
          <View className="gap-2">
            <Text size="meta" tone="danger">
              This message wasn’t sent
            </Text>
            <View className="flex-row gap-2">
              <Button label="Discard" variant="quiet" onPress={() => discard(key, message.id)} />
              <Button
                label="Try again"
                onPress={() => void retry(key, message.id).catch(() => undefined)}
              />
            </View>
          </View>
        ) : reactions.length || replies ? (
          <>
            {reactions.length ? (
              <View className="flex-row flex-wrap gap-1">
                {reactions.map(({ emoji, count, mine }) => (
                  <ReactionChip
                    key={emoji}
                    emoji={emoji}
                    count={count}
                    mine={mine}
                    onToggle={() => void react(message, emoji)}
                  />
                ))}
              </View>
            ) : null}
            {replies ? (
              <ThreadRepliesButton count={replies} onPress={() => onThread(message.id)} />
            ) : null}
          </>
        ) : undefined
      }
      onOpenPerson={() => onPerson(author.id)}
      onLongPress={held}
      accessibilityActions={
        still
          ? undefined
          : [
              { name: "reply", label: "Reply" },
              { name: "more", label: "Message actions" },
            ]
      }
      onAccessibilityAction={(event) =>
        event.nativeEvent.actionName === "reply" ? onReply(message) : onHold(message)
      }
    >
      {message.claim ? (
        <ClaimCard work={message.claim} />
      ) : message.text ? (
        <MessageText
          text={message.text}
          mentions={names}
          edited={message.edited}
          onMention={(name) => {
            const id =
              message.mentions.find((item) => item.name === name)?.id ??
              people.find((item) => item.ownerId && item.name === name)?.id;
            if (id && people.some((person) => person.id === id)) onPerson(id);
          }}
        />
      ) : null}
      {sending ? null : <LinkCards text={message.text} onHold={held} />}
      <MessageFiles message={message} onFile={onFile} onLibrary={onLibrary} onHold={held} />
    </ChannelMessage>
  );
  return still ? row : <SwipeToReply onReply={() => onReply(message)}>{row}</SwipeToReply>;
});
