import { useMemo, useState } from "react";
import { useChats, useMessages } from "@/model/chat_store";
import { authorOf } from "./Face";
import { FindSheet } from "./FindSheet";

/** How many pages one press reads back. */
const pages = 4;

/** Finds words in a chat. Older messages are read when the person asks for them. */
export function FindInChat({ chatId, open, onClose, onPick }: { chatId: string; open: boolean; onClose: () => void; onPick: (id: string) => void }) {
  const messages = useMessages(chatId);
  const people = useChats((state) => state.people);
  const history = useChats((state) => state.history[chatId]);
  const [loading, setLoading] = useState(false);
  const entries = useMemo(
    () =>
      open
        ? messages
            .toReversed()
            .filter((message) => !message.bySystem && message.text)
            .map((message) => ({ key: message.id, id: message.id, name: authorOf(message, people).name, text: message.text, at: message.at }))
        : [],
    [messages, open, people],
  );
  const load = async () => {
    setLoading(true);
    for (let page = 0; page < pages; page++) if (!(await useChats.getState().loadOlder(chatId).catch(() => false))) break;
    setLoading(false);
  };
  return (
    <FindSheet
      open={open}
      title="Search messages"
      label="Words in this chat"
      entries={entries}
      older={history && history !== "complete" ? { loading, onLoad: () => void load() } : undefined}
      onClose={onClose}
      onPick={onPick}
    />
  );
}
