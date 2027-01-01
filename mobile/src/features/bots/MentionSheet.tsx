import type { SignedBotRecord } from "@misty/agent-kit/bots/botCardTypes";
import {
  publishOwnerBotMention,
  updateOwnerBotMention,
  type OwnerBotMention,
} from "@misty/agent-kit/bots/botsApi";
import { BottomSheet, Button, Field, MessageText, Notice, Text } from "@misty-ui/mobile";
import { useEffect, useMemo, useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { authorOf } from "@/features/spaces/chats/Face";
import { botDraftOf } from "@/state/botMentions";
import { useChats, useMessage } from "@/state/chatStore";
import { requirePresenceStepUp } from "@/state/presenceLock";
import { ownerServer } from "@/state/ownerServer";
import { useStore } from "@/state/store";

/** A message that asked for the Bot, and the reply its owner reads and changes before anyone else sees it. */
export function MentionSheet({
  bot,
  mention: given,
  onClose,
  onChange,
}: {
  bot: SignedBotRecord;
  mention?: OwnerBotMention;
  onClose: () => void;
  onChange: (mention: OwnerBotMention) => void;
}) {
  const [mention, setMention] = useState(given);
  const [reply, setReply] = useState("");
  const { doing, problem, setProblem, run } = useDoing();
  if (given && given !== mention) {
    setMention(given);
    setReply(given.draft_body);
    setProblem(undefined);
  }
  const people = useChats((state) => state.people);
  const message = useMessage(mention?.space_id, mention?.source_message_id);
  const author = message ? authorOf(message, people).name : "Someone";
  // The Bot answers in its chat. What it wrote there is the draft until its owner changes it.
  const chat = useStore((state) => state.conversations.find((item) => item.id === bot.thread_id));
  const chatId = given ? bot.thread_id : "";
  useEffect(() => {
    if (chatId) void useStore.getState().load(chatId);
  }, [chatId]);
  const written = useMemo(() => botDraftOf(chat, mention), [chat, mention]);
  const [taken, setTaken] = useState("");
  if (
    mention &&
    written &&
    !written.live &&
    written.text &&
    taken !== mention.id &&
    !reply &&
    !mention.draft_body
  ) {
    setTaken(mention.id);
    setReply(written.text);
  }
  const text = reply.trim();
  const act = (name: string, work: (mention: OwnerBotMention) => Promise<OwnerBotMention>) => () =>
    void run(name, async () => {
      if (!mention) return;
      onChange(await work(mention));
      onClose();
    });
  const change = (edit: { status?: "dismissed"; draftBody?: string }) => (from: OwnerBotMention) =>
    updateOwnerBotMention(ownerServer, {
      botId: bot.id,
      mentionId: from.id,
      expectedRevision: from.revision,
      ...edit,
    });
  const published = mention?.status === "published";
  return (
    <BottomSheet
      open={Boolean(given)}
      onClose={onClose}
      title={`${author} asked ${bot.name}`}
      footer={
        published ? (
          <Button size="lg" label="Close" onPress={onClose} className="mx-3 mt-2" />
        ) : (
          <View className="flex-row flex-wrap items-center justify-end gap-2 px-3 pt-2">
            <Button
              size="lg"
              variant="quiet"
              label="Dismiss"
              busy={doing === "dismiss"}
              disabled={Boolean(doing)}
              className="mr-auto"
              onPress={act("dismiss", change({ status: "dismissed" }))}
            />
            <Button
              size="lg"
              label="Save draft"
              busy={doing === "save"}
              disabled={Boolean(doing) || !text || text === mention?.draft_body}
              onPress={act("save", change({ draftBody: text }))}
            />
            <Button
              size="lg"
              variant="primary"
              label="Publish"
              busy={doing === "publish"}
              disabled={Boolean(doing) || !text}
              onPress={act("publish", async (from) => {
                await requirePresenceStepUp(`Publish ${bot.name}'s reply to the Space`);
                return (
                  await publishOwnerBotMention(ownerServer, {
                    botId: bot.id,
                    mentionId: from.id,
                    body: text,
                  })
                ).mention;
              })}
            />
          </View>
        )
      }
    >
      <View className="gap-4 px-3 pb-1">
        <View className="rounded-xl bg-row-hover px-3.5 py-3">
          {message ? (
            <MessageText text={message.text} mentions={message.mentions.map((item) => item.name)} />
          ) : (
            <Text tone="muted">
              {message === null ? "The message was deleted." : "Opening the message"}
            </Text>
          )}
        </View>
        {problem ? <Notice tone="error" message={problem} /> : null}
        {published ? (
          <View className="gap-1 px-1">
            <Text size="meta" tone="muted" weight="medium">
              Reply
            </Text>
            <MessageText text={mention?.draft_body || "Published."} />
          </View>
        ) : (
          <Field
            multiline
            label="Reply"
            hint={
              written?.live
                ? `${bot.name} is still writing. Only you see this until you publish it.`
                : "Only you see this until you publish it."
            }
            value={reply}
            onChangeText={setReply}
            className="min-h-28"
          />
        )}
      </View>
    </BottomSheet>
  );
}
