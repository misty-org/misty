import { useMemo, useState } from "react";
import { FindSheet } from "@/features/spaces/chats/FindSheet";
import { useStore } from "@/state/store";
import { readTurn } from "@/state/turnReading";
import type { Conversation } from "@/state/types";

/** How many older turn pages one press loads. */
const pages = 4;

/** Finds words in what was asked and answered, and goes there. */
export function FindInConversation({
  open,
  conversation,
  onClose,
  onPick,
}: {
  open: boolean;
  conversation: Conversation;
  onClose: () => void;
  onPick: (runId: string) => void;
}) {
  const [loading, setLoading] = useState(false);
  const entries = useMemo(
    () =>
      open
        ? conversation.turns.toReversed().flatMap((turn) => {
            const { said, answer, reply, at } = readTurn(turn);
            const id = turn.run.id;
            const replyText = answer || reply?.content?.trim() || "";
            const saidText = [said?.quote, said?.body].filter(Boolean).join("\n");
            return [
              ...(replyText ? [{ key: `${id}-answer`, id, name: "Agent", text: replyText, at }] : []),
              ...(saidText ? [{ key: `${id}-said`, id, name: "You", text: saidText, at }] : []),
            ];
          })
        : [],
    [conversation.turns, open],
  );
  const load = async () => {
    setLoading(true);
    try {
      for (let page = 0; page < pages; page++) {
        const before = useStore.getState().conversations.find((item) => item.id === conversation.id);
        if (!before?.earlier) break;
        const firstId = before.turns[0]?.run.id;
        await useStore.getState().loadOlder(conversation.id);
        const after = useStore.getState().conversations.find((item) => item.id === conversation.id);
        if (!after?.earlier || after.turns[0]?.run.id === firstId) break;
      }
    } catch {
      // Keep whatever turns loaded so far searchable.
    } finally {
      setLoading(false);
    }
  };
  return (
    <FindSheet
      open={open}
      title="Find in conversation"
      label="Words in this conversation"
      entries={entries}
      older={conversation.earlier ? { loading, onLoad: () => void load() } : undefined}
      onClose={onClose}
      onPick={onPick}
    />
  );
}
