import { useMemo } from "react";
import { create } from "zustand";
import * as sample from "./chat_sample";
import type { Chat, Message, Person, Space } from "./chat_types";

export const me = sample.me;

type Store = {
  spaces: Space[];
  people: Person[];
  chats: Chat[];
  messages: Message[];
  /** The Space Chats shows. */
  spaceId: string;
  /** What is typed but not sent, by chat or thread. */
  drafts: Record<string, string>;
  /** Who is writing, by chat or thread. */
  typing: Record<string, string[]>;
  openSpace: (id: string) => void;
  read: (chatId: string) => void;
  setMuted: (chatId: string, muted: boolean) => void;
  setDraft: (key: string, text: string) => void;
  send: (chatId: string, text: string, to?: { replyTo?: string; threadOf?: string }) => void;
  edit: (id: string, text: string) => void;
  remove: (id: string) => void;
  react: (id: string, emoji: string) => void;
  setPinned: (id: string, pinned: boolean) => void;
  /** Posts a Bot's reply once its owner has approved it. */
  post: (id: string) => void;
  /** Opens the chat with exactly these people, made if there is none yet. */
  direct: (personIds: string[]) => string;
};

let made = 0;
const newId = () => `local-chat-${++made}`;

/** Everything Chats reads. It holds sample data until the real client replaces it. */
export const useChats = create<Store>((set, get) => {
  const change = (id: string, edit: (message: Message) => Partial<Message>) =>
    set((state) => ({
      messages: state.messages.map((item) => (item.id === id ? { ...item, ...edit(item) } : item)),
    }));
  const changeChat = (id: string, edit: Partial<Chat>) =>
    set((state) => ({ chats: state.chats.map((item) => (item.id === id ? { ...item, ...edit } : item)) }));
  const add = (message: Omit<Message, "id" | "at">) =>
    set((state) => ({ messages: [...state.messages, { ...message, id: newId(), at: Date.now() }] }));

  /** The person's own Bot answers a mention with a draft for them to approve. */
  const askBot = (bot: Person, chatId: string, threadOf?: string) => {
    const key = threadOf ?? chatId;
    const typing = (ids: (now: string[]) => string[]) =>
      set((state) => ({ typing: { ...state.typing, [key]: ids(state.typing[key] ?? []) } }));
    typing((now) => [...now.filter((id) => id !== bot.id), bot.id]);
    setTimeout(() => {
      typing((now) => now.filter((id) => id !== bot.id));
      add({ chatId, authorId: bot.id, threadOf, draft: true, text: sample.botReplies[bot.id] ?? "I'm on it." });
    }, 2500);
  };

  return {
    spaces: sample.spaces,
    people: sample.people,
    chats: sample.chats,
    messages: sample.messages,
    spaceId: sample.spaces[0]!.id,
    drafts: {},
    typing: {},
    openSpace: (spaceId) => set({ spaceId }),
    read: (chatId) => {
      if (get().chats.find((item) => item.id === chatId)?.unread) changeChat(chatId, { unread: 0 });
    },
    setMuted: (chatId, muted) => changeChat(chatId, { muted }),
    setDraft: (key, text) => set((state) => ({ drafts: { ...state.drafts, [key]: text } })),
    send: (chatId, text, to) => {
      add({ chatId, authorId: me, text, ...to });
      const chat = get().chats.find((item) => item.id === chatId);
      for (const bot of get().people)
        if (bot.ownerId === me && chat?.memberIds.includes(bot.id) && text.includes(`@${bot.name}`))
          askBot(bot, chatId, to?.threadOf);
    },
    edit: (id, text) => change(id, (item) => (item.text === text ? {} : { text, edited: true })),
    remove: (id) => set((state) => ({ messages: state.messages.filter((item) => item.id !== id) })),
    react: (id, emoji) =>
      change(id, ({ reactions = [] }) => {
        const given = reactions.find((item) => item.emoji === emoji);
        if (!given) return { reactions: [...reactions, { emoji, by: [me] }] };
        const by = given.by.includes(me) ? given.by.filter((person) => person !== me) : [...given.by, me];
        return {
          reactions: reactions
            .map((item) => (item === given ? { emoji, by } : item))
            .filter((item) => item.by.length),
        };
      }),
    setPinned: (id, pinned) => change(id, () => ({ pinned })),
    post: (id) =>
      set((state) => {
        const posted = state.messages.find((item) => item.id === id);
        if (!posted) return {};
        const rest = state.messages.filter((item) => item !== posted);
        return { messages: [...rest, { ...posted, draft: false, at: Date.now() }] };
      }),
    direct: (personIds) => {
      const { chats, spaceId } = get();
      const memberIds = [me, ...personIds];
      const known = chats.find(
        (item) =>
          item.spaceId === spaceId &&
          (item.kind === "direct" || item.kind === "group") &&
          item.memberIds.length === memberIds.length &&
          memberIds.every((id) => item.memberIds.includes(id)),
      );
      if (known) return known.id;
      const id = newId();
      const kind = personIds.length > 1 ? "group" : "direct";
      set({ chats: [...chats, { id, spaceId, kind, name: "", memberIds, unread: 0 }] });
      return id;
    },
  };
});

export const isDirect = (chat: Chat) => chat.kind === "direct" || chat.kind === "group";
export const unreadIn = (chats: Chat[]) => chats.reduce((sum, chat) => sum + (chat.muted ? 0 : chat.unread), 0);

/** The people in a chat other than the one holding the phone. */
export const othersIn = (chat: Chat, people: Person[]) =>
  people.filter((person) => person.id !== me && chat.memberIds.includes(person.id));

/** What a chat is called: its own name, or the people in it. */
export function chatName(chat: Chat, people: Person[]) {
  if (chat.name) return chat.name;
  const others = othersIn(chat, people);
  return others.length === 1 ? others[0]!.name : others.map((person) => person.name.split(" ")[0]).join(", ");
}

/** A chat's own messages, or with `threadOf` one thread's, oldest first. */
export function useMessages(chatId: string, threadOf?: string) {
  const messages = useChats((state) => state.messages);
  return useMemo(
    () => messages.filter((item) => item.chatId === chatId && item.threadOf === threadOf).sort((a, b) => a.at - b.at),
    [chatId, messages, threadOf],
  );
}
