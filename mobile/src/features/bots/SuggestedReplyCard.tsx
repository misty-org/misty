import { Badge, Button, ConfirmSheet, Field, Text } from "@misty-ui/mobile";
import { useState } from "react";
import { View } from "react-native";
import { useBots, type SuggestedReply } from "@/state/botStore";
import { useChats } from "@/state/chatStore";

/** A reply a Bot suggests for a Space. Only its owner sees it, until they post it as themselves. */
export function SuggestedReplyCard({ reply }: { reply: SuggestedReply }) {
  const space = useChats((state) => state.spaces.find((item) => item.id === reply.space_id)?.name);
  const channel = useChats(
    (state) => state.chats.find((item) => item.id === reply.channel_id)?.name,
  );
  const posted = useBots((state) => Boolean(state.postedReplies[reply.id])) || reply.posted;
  const [text, setText] = useState(reply.text);
  const [editing, setEditing] = useState(false);
  const [dropped, setDropped] = useState(false);
  const [asking, setAsking] = useState(false);
  const where = [channel && `#${channel}`, space ?? "a Space you left"]
    .filter(Boolean)
    .join(" in ");
  if (dropped) return null;
  return (
    <View className="mx-3 gap-2.5 rounded-xl bg-row-hover p-3.5">
      <Text size="meta" tone="muted">{`For ${where}`}</Text>
      {editing ? (
        <Field multiline label="Reply" value={text} onChangeText={setText} className="min-h-24" />
      ) : (
        <Text>{text}</Text>
      )}
      {posted ? (
        <View className="flex-row">
          <Badge label="Posted as you" tone="green" />
        </View>
      ) : (
        <View className="flex-row flex-wrap items-center justify-end gap-2">
          <Button
            variant="quiet"
            label="Drop"
            className="mr-auto"
            onPress={() => setDropped(true)}
          />
          <Button
            label={editing ? "Done" : "Edit"}
            disabled={editing && !text.trim()}
            onPress={() => setEditing(!editing)}
          />
          <Button
            variant="primary"
            label="Post"
            disabled={!text.trim() || !space}
            onPress={() => setAsking(true)}
          />
        </View>
      )}
      <ConfirmSheet
        open={asking}
        onClose={() => setAsking(false)}
        title={`Post to ${where}?`}
        body="Everyone who can read it there sees this reply, posted as you."
        confirm="Post"
        onConfirm={async () => {
          await useBots.getState().postReply(reply, text.trim());
          setEditing(false);
        }}
      />
    </View>
  );
}
