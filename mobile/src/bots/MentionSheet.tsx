import type { BotRecord } from "@misty/work/bots/bot_identity";
import { publishOwnerBotMention, updateOwnerBotMention, type OwnerBotMention } from "@misty/work/bots/bots_api";
import { BottomSheet, Button, Field, MessageText, Notice, Text } from "@misty/ui-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { useChats } from "@/model/chat_store";
import { server } from "@/model/server";

/** A message that asked for the Bot, and the reply its owner reads and changes before anyone else sees it. */
export function MentionSheet({ bot, mention: given, onClose, onChange }: { bot: BotRecord; mention?: OwnerBotMention; onClose: () => void; onChange: (mention: OwnerBotMention) => void }) {
  // It is still there while the sheet leaves.
  const [mention, setMention] = useState(given);
  const [reply, setReply] = useState("");
  const { doing, problem, setProblem, run } = useDoing();
  if (given && given !== mention) {
    setMention(given);
    setReply(given.draft_body);
    setProblem(undefined);
  }
  const { messages, people } = useChats();
  const message = messages.find((item) => item.id === mention?.source_message_id);
  const author = people.find((item) => item.id === message?.authorId)?.name ?? "Someone";
  const text = reply.trim();
  const act = (name: string, work: (mention: OwnerBotMention) => Promise<OwnerBotMention>) => () =>
    void run(name, async () => {
      if (!mention) return;
      onChange(await work(mention));
      onClose();
    });
  const change = (edit: { status?: "dismissed"; draftBody?: string }) => (from: OwnerBotMention) =>
    updateOwnerBotMention(server, { botId: bot.botId, mentionId: from.id, expectedRevision: from.revision, ...edit });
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
            <Button size="lg" variant="quiet" label="Dismiss" busy={doing === "dismiss"} disabled={Boolean(doing)} className="mr-auto" onPress={act("dismiss", change({ status: "dismissed" }))} />
            <Button size="lg" label="Save draft" busy={doing === "save"} disabled={Boolean(doing) || !text || text === mention?.draft_body} onPress={act("save", change({ draftBody: text }))} />
            <Button
              size="lg"
              variant="primary"
              label="Publish"
              busy={doing === "publish"}
              disabled={Boolean(doing) || !text}
              onPress={act("publish", async (from) => (await publishOwnerBotMention(server, { botId: bot.botId, mentionId: from.id, body: text })).mention)}
            />
          </View>
        )
      }
    >
      <View className="gap-4 px-3 pb-1">
        <View className="rounded-xl bg-row-hover px-3.5 py-3">
          {message ? <MessageText text={message.text} /> : <Text tone="muted">The message was deleted.</Text>}
        </View>
        {problem ? <Notice tone="error" message={problem} /> : null}
        {published ? (
          <View className="gap-1 px-1">
            <Text size="meta" tone="muted" weight="medium">Reply</Text>
            <MessageText text={mention?.draft_body || "Published."} />
          </View>
        ) : (
          <Field multiline label="Reply" hint="Only you see this until you publish it." value={reply} onChangeText={setReply} className="min-h-28" />
        )}
      </View>
    </BottomSheet>
  );
}
