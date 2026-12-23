import {
  Button,
  ChannelMessage,
  ChannelReply,
  MessageText,
  ReactionChip,
  SwipeToReply,
  Text,
  ThreadRepliesButton,
} from "@misty/ui-native";
import { memo, useMemo } from "react";
import { View } from "react-native";
import { me, messageLine, useChats } from "@/model/chat_store";
import type { Message, MessageFile, Person } from "@/model/chat_types";
import { Face, Faces } from "./Face";
import { MessageFiles } from "./MessageFiles";
import { clock } from "./time";

export type MessageRowProps = {
  message: Message;
  grouped: boolean;
  /** Being answered or edited, or just jumped to. */
  active: boolean;
  /** Their role's color. */
  nameColor?: string;
  /** The names that count as mentions in this chat. */
  mentions: readonly string[];
  /** The replies in its thread. Left out inside a thread. */
  replies?: readonly Message[];
  onReply: (message: Message) => void;
  onHold: (message: Message) => void;
  onPerson: (id: string) => void;
  onThread: (id: string) => void;
  onJump: (id: string) => void;
  onFile: (file: MessageFile) => void;
  onLibrary: (id: string) => void;
};

/** A message as its chat draws it, with what it answers, its reactions and its thread. */
export const MessageRow = memo(function MessageRow({
  message,
  grouped,
  active,
  mentions,
  replies = [],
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
  const messages = useChats((state) => state.messages);
  const { react, post, remove } = useChats.getState();
  const byId = useMemo(() => new Map(people.map((person) => [person.id, person])), [people]);
  const author = byId.get(message.authorId);
  const answered = message.replyTo ? messages.find((item) => item.id === message.replyTo) : undefined;
  const answeredAuthor = answered && byId.get(answered.authorId);
  if (!author) return null;

  const myName = byId.get(me)?.name;
  const mentioned = message.authorId !== me && Boolean(myName) && message.text.includes(`@${myName}`);
  const repliers = [...new Set(replies.map((item) => item.authorId))]
    .map((id) => byId.get(id))
    .filter((person): person is Person => Boolean(person));
  const reactions = message.reactions ?? [];

  const row = (
    <ChannelMessage
      avatar={<Face person={author} />}
      name={author.name}
      nameColor={nameColor}
      time={clock(message.at)}
      spoken={`${author.name}, ${clock(message.at)}. ${messageLine(message)}${message.edited ? ", edited" : ""}`}
      grouped={grouped}
      active={active}
      mentioned={mentioned}
      reply={
        message.replyTo ? (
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
        message.draft ? (
          <View className="gap-2">
            <Text size="meta" tone="muted">Only you can see this until you post it</Text>
            <View className="flex-row gap-2">
              <Button label="Discard" variant="quiet" onPress={() => remove(message.id)} />
              <Button label="Post" variant="primary" onPress={() => post(message.id)} />
            </View>
          </View>
        ) : reactions.length || replies.length ? (
          <>
            {reactions.length ? (
              <View className="flex-row flex-wrap gap-1">
                {reactions.map(({ emoji, by }) => (
                  <ReactionChip key={emoji} emoji={emoji} count={by.length} mine={by.includes(me)} onToggle={() => react(message.id, emoji)} />
                ))}
              </View>
            ) : null}
            {replies.length ? (
              <ThreadRepliesButton
                count={replies.length}
                faces={<Faces people={repliers} label={repliers.map((person) => person.name).join(", ")} />}
                onPress={() => onThread(message.id)}
              />
            ) : null}
          </>
        ) : undefined
      }
      onOpenPerson={() => onPerson(author.id)}
      onLongPress={message.draft ? undefined : () => onHold(message)}
      accessibilityActions={message.draft ? undefined : [{ name: "reply", label: "Reply" }, { name: "more", label: "Message actions" }]}
      onAccessibilityAction={(event) => (event.nativeEvent.actionName === "reply" ? onReply(message) : onHold(message))}
    >
      {message.text ? (
        <MessageText
          text={message.text}
          mentions={mentions}
          edited={message.edited}
          onMention={(name) => {
            const person = people.find((item) => item.name === name);
            if (person) onPerson(person.id);
          }}
        />
      ) : null}
      <MessageFiles message={message} onFile={onFile} onLibrary={onLibrary} />
    </ChannelMessage>
  );
  return message.draft ? row : <SwipeToReply onReply={() => onReply(message)}>{row}</SwipeToReply>;
});
