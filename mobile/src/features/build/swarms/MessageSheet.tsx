import { BottomSheet, Button, Field, Text } from "@misty-ui/mobile";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { useStore } from "@/state/store";

export type MessageTo = { title: string; line?: string; conversations: string[] };

/**
 * Writes to one chat of a swarm, or to several at once. Each gets it as a message of its own, the way it would in the
 * chat, so it also waits on the phone when there is no connection.
 */
export function MessageSheet({ to, onClose }: { to?: MessageTo; onClose: () => void }) {
  const [text, setText] = useState("");
  const { doing, problem, setProblem, run } = useDoing();
  // The ones that got it already aren't sent it again when another refused.
  const [sent, setSent] = useState<string[]>([]);
  const close = () => {
    if (doing) return;
    setText("");
    setSent([]);
    setProblem(undefined);
    onClose();
  };
  const send = async () => {
    const words = text.trim();
    const done = await run("send", async () => {
      const { conversations, loadList } = useStore.getState();
      // A chat the swarm just started may not be in the list here yet.
      if (to?.conversations.some((id) => !conversations.some((item) => item.id === id)))
        await loadList();
      const failed: string[] = [];
      for (const id of to?.conversations ?? []) {
        if (sent.includes(id)) continue;
        try {
          await useStore.getState().send(id, { text: words });
          setSent((now) => [...now, id]);
        } catch (reason) {
          const title = useStore.getState().conversations.find((item) => item.id === id)?.title;
          failed.push(
            `${title || "One chat"}: ${reason instanceof Error ? reason.message : String(reason)}`,
          );
        }
      }
      if (failed.length)
        throw new Error(
          [...failed, failed.length < (to?.conversations.length ?? 0) ? "The others have it." : ""]
            .filter(Boolean)
            .join(" "),
        );
    });
    if (!done) return;
    setText("");
    setSent([]);
    onClose();
  };
  return (
    <BottomSheet
      open={Boolean(to)}
      onClose={close}
      title={to?.title ?? "Message"}
      footer={
        <Button
          size="lg"
          variant="primary"
          label="Send"
          busy={Boolean(doing)}
          disabled={!text.trim() || Boolean(doing)}
          className="mx-3 mt-3"
          onPress={() => void send()}
        />
      }
    >
      <View className="gap-2 px-3 pb-1">
        {to?.line ? (
          <Text size="meta" tone="muted" className="px-1">
            {to.line}
          </Text>
        ) : null}
        <Field
          multiline
          autoFocus
          label="Message"
          error={problem}
          value={text}
          onChangeText={setText}
          className="max-h-52 min-h-24"
        />
      </View>
    </BottomSheet>
  );
}
