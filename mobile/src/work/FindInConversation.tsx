import { useMemo } from "react";
import { FindSheet } from "@/chats/FindSheet";
import { readTurn } from "@/model/turn_reading";
import type { Conversation } from "@/model/types";

/** Finds words in what was asked and answered, and goes there. */
export function FindInConversation({ open, conversation, onClose, onPick }: { open: boolean; conversation: Conversation; onClose: () => void; onPick: (runId: string) => void }) {
  const entries = useMemo(
    () =>
      open
        ? conversation.turns.toReversed().flatMap((turn) => {
            const { said, answer, at } = readTurn(turn);
            const id = turn.run.id;
            return [
              ...(answer ? [{ key: `${id}-answer`, id, name: "Agent", text: answer, at }] : []),
              ...(said?.body ? [{ key: `${id}-said`, id, name: "You", text: said.body, at }] : []),
            ];
          })
        : [],
    [conversation.turns, open],
  );
  return <FindSheet open={open} title="Find in conversation" label="Words in this conversation" entries={entries} onClose={onClose} onPick={onPick} />;
}
