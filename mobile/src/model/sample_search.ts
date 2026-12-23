import { fold } from "@misty/work/search/search_rank";
import { useChats } from "./chat_store";
import { defaultChatId } from "./chat_types";
import type { Route } from "./sample_route";

// How the invented server searches. Delete this file when the real client lands.

const wordsOf = (text: string) => fold(text).split(/[^\p{L}\p{N}]+/u).filter(Boolean);
/** Every word asked for starts one that was said, as on the server. */
const said = (text: string, query: string) => {
  const there = wordsOf(text);
  return wordsOf(query).every((word) => there.some((each) => each.startsWith(word)));
};

export const searchRoutes: Route[] = [
  ["GET", /^\/spaces\/([^/]+)\/messages\/search\?(.*)$/, (_, space, query) => {
    const asked = new URLSearchParams(query);
    const { chats, messages, people } = useChats.getState();
    const inside = new Set(chats.flatMap((chat) => (chat.spaceId === space ? [chat.id] : [])));
    return {
      messages: messages
        .filter((item) => inside.has(item.chatId) && !item.draft && said(item.text, asked.get("q") ?? ""))
        .sort((a, b) => b.at - a.at)
        .slice(0, Number(asked.get("limit") ?? 20))
        .map((item) => ({
          id: item.id,
          sender_user_id: item.authorId,
          sender_name: people.find((person) => person.id === item.authorId)?.name ?? "",
          content: [{ type: "text", text: item.text }],
          conversation_id: item.chatId === defaultChatId(space ?? "") ? undefined : item.chatId,
          thread_root_id: item.threadOf,
          created_at: new Date(item.at).toISOString(),
        })),
    };
  }],
];
