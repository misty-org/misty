import { createSpaceChatAPI, spaceMessagePageSize } from "@misty/work/spaces/chat_api";
import { createSpaceConversationsAPI } from "@misty/work/spaces/conversation_messages_api";
import {
  buildMessageSpans,
  historyAfterNewestPage,
  mergeNewestSpaceMessagePage,
  mergeSavedSpaceMessage,
  mergeSpaceMessages,
  noteDeletedSpaceMessage,
  oldestServerMessage,
  withThreadReply,
  withoutThreadReply,
  type SpaceMessageHistory,
} from "@misty/work/spaces/message_list";
import type { MessageAttachment, SpaceMessage, SpaceMessageArtifact, SpaceThread } from "@misty/work/spaces/message_types";
import { createSpacePinsAPI } from "@misty/work/spaces/pins_api";
import type { SpaceRequest } from "@misty/work/spaces/space_request";
import { useEffect, useMemo } from "react";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { useAccount } from "./account_store";
import { reasonOf } from "./reason";
import { startBotMentions } from "./bot_mentions";
import type { Chat, Message, Person, Space } from "./chat_types";
import { defaultChatId } from "./chat_types";
import { keptOnPhone } from "./kept";
import { requirePresenceStepUp } from "./presence_lock";
import { server } from "./server";
import { messageOf } from "./space_message";

/** Current authenticated user ID, updated live whenever the account changes. */
export let me = useAccount.getState().account?.id ?? "";
useAccount.subscribe((state) => {
  me = state.account?.id ?? "";
});

export const currentUserId = () => useAccount.getState().account?.id ?? me;

const request: SpaceRequest = (path, init) => server(path, init);
export const chatApi = { ...createSpaceChatAPI(request), ...createSpaceConversationsAPI(request), ...createSpacePinsAPI(request) };

/** What goes with the words of a new message. */
export type Sent = {
  replyTo?: string;
  threadOf?: string;
  attachments?: MessageAttachment[];
  library?: SpaceMessageArtifact[];
  /** Runs once the message is on its way, so its words can leave the box. */
  onStart?: () => void;
};

/** Who can be named in a chat, besides the people in it. */
export type Roles = readonly { id: string; name: string }[];

type Store = {
  spaces: Space[];
  people: Person[];
  chats: Chat[];
  /** What is loaded of each chat, or of a thread by the message it hangs from. The oldest is first. */
  rows: Record<string, SpaceMessage[]>;
  /** Whether a chat or thread has older messages than those. Left out until it was read once. */
  history: Record<string, SpaceMessageHistory>;
  /** Messages looked up one at a time, such as one that is quoted. Null for a deleted one. */
  single: Record<string, SpaceMessage | null>;
  /** What is pinned in a chat, once someone looked. */
  pins: Record<string, SpaceMessage[]>;
  /** The threads this person is in, by Space. */
  threads: Record<string, SpaceThread[]>;
  /** Why something didn't work, by chat or thread. */
  problems: Record<string, string>;
  /** The open Space. Everything but the person's own pages shows what is in it. */
  spaceId: string;
  /** What is typed but not sent, by chat or thread. */
  drafts: Record<string, string>;
  /** Who is writing, by chat. */
  typing: Record<string, string[]>;
  /** Switches the whole app to a Space the person is in. */
  openSpace: (id: string) => void;
  /** Reads the newest messages again. */
  loadMessages: (chatId: string) => Promise<void>;
  loadReplies: (root: Message) => Promise<void>;
  /** Reads the page before the oldest message shown. Answers false when there is none. */
  loadOlder: (key: string) => Promise<boolean>;
  /** Reads back until a message is there. */
  reach: (key: string, message: Message) => Promise<boolean>;
  /** Looks up one message, such as one that is quoted or was pinned. */
  find: (spaceId: string, id: string) => Promise<Message | undefined>;
  loadPins: (chatId: string) => Promise<void>;
  loadThreads: (spaceId: string) => Promise<void>;
  read: (chatId: string) => void;
  readThread: (root: Message) => void;
  setMuted: (chatId: string, muted: boolean) => void;
  setDraft: (key: string, text: string) => void;
  dismiss: (key: string) => void;
  send: (chatId: string, text: string, sent?: Sent) => Promise<void>;
  /** Sends a message again that didn't get through. */
  retry: (key: string, id: string) => Promise<void>;
  /** Takes away a message that didn't get through. */
  discard: (key: string, id: string) => void;
  edit: (message: Message, text: string) => Promise<void>;
  remove: (message: Message) => Promise<void>;
  react: (message: Message, emoji: string) => Promise<void>;
  setPinned: (message: Message, pinned: boolean) => Promise<void>;
};

let made = 0;
const newNonce = () => `phone_${Date.now().toString(36)}_${++made}`;

/** The conversation behind a chat, as the server names it. A Space's own chat has none. */
export const conversationOf = (chat: Pick<Chat, "id" | "spaceId">) => (chat.id === defaultChatId(chat.spaceId) ? "" : chat.id);
const conversationIn = (message: Message) => (message.chatId === defaultChatId(message.spaceId) ? "" : message.chatId);

/** Where a message is listed: in its chat, or in the thread it answers in. */
export const listOf = (message: Pick<Message, "chatId" | "threadOf">) => message.threadOf ?? message.chatId;

/** Space chats and messages of the server. Only the list of chats stays on the phone. */
export const useChats = create<Store>()(
  persist(
    (set, get) => {
      const chatOf = (id: string) => get().chats.find((item) => item.id === id);
      const changeChat = (id: string, edit: Partial<Chat>) =>
        set((state) => ({ chats: state.chats.map((item) => (item.id === id ? { ...item, ...edit } : item)) }));
      const fail = (key: string, reason: unknown) => set((state) => ({ problems: { ...state.problems, [key]: reasonOf(reason) } }));
      const settle = (key: string) =>
        set((state) => {
          if (!(key in state.problems)) return {};
          const { [key]: _, ...problems } = state.problems;
          return { problems };
        });

      /** The part of a Space's people a message can name. */
      const spans = (chat: Chat, text: string) => {
        const { people } = get();
        const inside = people.filter((person) => !person.ownerId && chat.memberIds.includes(person.id));
        const roles = chat.kind === "text" || chat.kind === "voice" ? (rolesOf.current?.(chat.spaceId) ?? []) : [];
        return buildMessageSpans(
          text,
          inside.map(({ id, name }) => ({ space_id: chat.spaceId, user_id: id, name, email: "", role: "member", joined_at: "", read_message_seq: 0 })),
          [],
          roles,
        );
      };

      /** Everyone in the chat sees a message, so whoever holds the phone shows it is theirs first. */
      const confirmed = async (key: string) => {
        settle(key);
        try {
          await requirePresenceStepUp("Confirm posting this message to your Space");
        } catch (reason) {
          fail(key, reason);
          throw reason;
        }
      };

      const deliver = async (key: string, row: SpaceMessage) => {
        const chat = chatOf(row.conversation_id || defaultChatId(row.space_id));
        const nonce = row.client_nonce ?? "";
        if (!chat || !nonce) return;
        settle(key);
        const put = (next: SpaceMessage) => set((state) => ({ rows: { ...state.rows, [key]: mergeSpaceMessages(state.rows[key] ?? [], [next]) } }));
        put({ ...row, local_delivery_state: "sending" });
        const artifacts = (row.artifacts ?? []).map((item) => item.id);
        const attachments = (row.attachments ?? []).map((item) => item.id);
        const [answers, root] = [row.reply_to_message_id ?? "", row.thread_root_id ?? ""];
        const conversation = conversationOf(chat);
        try {
          const { message } = conversation
            ? await chatApi.sendConversationMessage(chat.spaceId, conversation, row.content, artifacts, attachments, answers, nonce, "text", root)
            : await chatApi.sendMessage(chat.spaceId, row.content, artifacts, attachments, answers, nonce, root);
          set((state) => withNewMessage(state, { ...message, client_nonce: message.client_nonce || nonce }));
          const saved = messageOf(message);
          await startBotMentions(chat, saved, get().people).catch((reason: unknown) => fail(key, reason));
        } catch (reason) {
          // The server may have taken it before the connection went, and its event has replaced the row then.
          if (get().rows[key]?.some((item) => item.client_nonce === nonce && item.local_delivery_state)) {
            put({ ...row, local_delivery_state: "failed" });
            fail(key, reason);
          }
        }
      };

      /** Changes a message wherever it is listed. */
      const change = (id: string, edit: (row: SpaceMessage) => SpaceMessage) => set((state) => changedRows(state, id, edit));
      const save = (saved: SpaceMessage) =>
        change(saved.id, (row) => mergeSavedSpaceMessage([row], saved)[0] ?? saved);

      return {
        spaces: [],
        people: [],
        chats: [],
        rows: {},
        history: {},
        single: {},
        pins: {},
        threads: {},
        problems: {},
        spaceId: "",
        drafts: {},
        typing: {},

        openSpace: (spaceId) => {
          if (spaceId !== get().spaceId && get().spaces.some((space) => space.id === spaceId)) set({ spaceId });
        },

        loadMessages: async (chatId) => {
          const chat = chatOf(chatId);
          if (!chat || chat.kind === "voice") return;
          try {
            const conversation = conversationOf(chat);
            const { messages } = conversation ? await chatApi.conversationMessages(chat.spaceId, conversation) : await chatApi.messages(chat.spaceId);
            set((state) => putPage(state, chatId, messages, spaceMessagePageSize));
            settle(chatId);
          } catch (reason) {
            fail(chatId, reason);
          }
        },

        loadReplies: async (root) => {
          try {
            const { messages, has_older } = await chatApi.threadReplies(root.spaceId, root.id);
            set((state) => putPage(state, root.id, messages, has_older ? 0 : Infinity));
            settle(root.id);
          } catch (reason) {
            fail(root.id, reason);
          }
        },

        loadOlder: async (key) => {
          const { rows, history } = get();
          const oldest = oldestServerMessage(rows[key] ?? []);
          if (!oldest || history[key] !== "more") return false;
          set((state) => ({ history: { ...state.history, [key]: "loading" } }));
          try {
            const inThread = oldest.thread_root_id === key;
            const { messages, more } = inThread
              ? await chatApi.threadReplies(oldest.space_id, key, oldest.seq).then((page) => ({ messages: page.messages, more: page.has_older }))
              : await (oldest.conversation_id
                  ? chatApi.conversationMessages(oldest.space_id, oldest.conversation_id, oldest.seq)
                  : chatApi.messages(oldest.space_id, oldest.seq)
                ).then((page) => ({ messages: page.messages, more: page.messages.length >= spaceMessagePageSize }));
            set((state) => ({
              rows: { ...state.rows, [key]: mergeSpaceMessages(state.rows[key] ?? [], messages) },
              history: { ...state.history, [key]: more && messages.length ? "more" : "complete" },
            }));
            return messages.length > 0;
          } catch (reason) {
            set((state) => ({ history: { ...state.history, [key]: "more" } }));
            fail(key, reason);
            return false;
          }
        },

        reach: async (key, message) => {
          const there = () => get().rows[key]?.some((row) => row.id === message.id);
          // A page is 50 messages. Further back than this, opening it would take longer than scrolling there is worth.
          for (let pages = 0; !there() && pages < 40; pages++) {
            const oldest = oldestServerMessage(get().rows[key] ?? []);
            if (!oldest || oldest.seq <= message.seq || !(await get().loadOlder(key))) break;
          }
          return Boolean(there());
        },

        find: async (spaceId, id) => {
          const known = lookUp(get(), id);
          if (known !== undefined) return known ? messageOf(known) : undefined;
          try {
            const { messages } = await chatApi.messagesAround(spaceId, id);
            const found = messages.find((row) => row.id === id) ?? null;
            set((state) => ({ single: { ...state.single, [id]: found } }));
            return found ? messageOf(found) : undefined;
          } catch (reason) {
            if ((reason as { status?: number }).status !== 404) throw reason;
            set((state) => ({ single: { ...state.single, [id]: null } }));
            return undefined;
          }
        },

        loadPins: async (chatId) => {
          const chat = chatOf(chatId);
          if (!chat || chat.kind === "voice") return;
          const pinned = await chatApi.pinnedMessages(chat.spaceId, conversationOf(chat));
          set((state) => ({ pins: { ...state.pins, [chatId]: pinned } }));
        },

        loadThreads: async (spaceId) => {
          const { threads } = await chatApi.threads(spaceId);
          set((state) => ({ threads: { ...state.threads, [spaceId]: threads } }));
        },

        read: (chatId) => {
          const chat = chatOf(chatId);
          if (!chat) return;
          const newest = get().rows[chatId]?.findLast((row) => !row.local_delivery_state);
          if (!newest) {
            // From the list nothing is loaded yet, so the newest message has to be asked for first.
            if (chat.unread)
              void get()
                .loadMessages(chatId)
                .then(() => get().rows[chatId]?.length && get().read(chatId));
            return;
          }
          if (!chat.unread && (told.get(chatId) ?? 0) >= newest.seq) return;
          const before = told.get(chatId) ?? 0;
          told.set(chatId, newest.seq);
          if (chat.unread) changeChat(chatId, { unread: 0 });
          const conversation = conversationOf(chat);
          (conversation ? chatApi.markConversationRead(chat.spaceId, conversation, newest.seq) : chatApi.markRead(chat.spaceId, newest.seq)).catch(() => told.set(chatId, before));
        },

        readThread: (root) => {
          const newest = get().rows[root.id]?.findLast((row) => !row.local_delivery_state);
          if (!newest || (told.get(root.id) ?? 0) >= newest.seq) return;
          const before = told.get(root.id) ?? 0;
          told.set(root.id, newest.seq);
          set((state) => ({
            threads: {
              ...state.threads,
              [root.spaceId]: (state.threads[root.spaceId] ?? []).map((item) => (item.root.id === root.id ? { ...item, unread_count: 0 } : item)),
            },
          }));
          chatApi.markThreadRead(root.spaceId, root.id, newest.seq).catch(() => told.set(root.id, before));
        },

        setMuted: (chatId, muted) => changeChat(chatId, { muted }),
        setDraft: (key, text) => set((state) => ({ drafts: { ...state.drafts, [key]: text } })),
        dismiss: settle,

        send: async (chatId, text, sent = {}) => {
          const chat = chatOf(chatId);
          if (!chat) throw new Error("This chat is gone.");
          await confirmed(sent.threadOf ?? chatId);
          const { account } = useAccount.getState();
          const nonce = newNonce();
          sent.onStart?.();
          await deliver(sent.threadOf ?? chatId, {
            // After everything the server has numbered, until it numbers this one.
            seq: Number.MAX_SAFE_INTEGER - 1_000_000 + made,
            id: nonce,
            client_nonce: nonce,
            space_id: chat.spaceId,
            conversation_id: conversationOf(chat) || undefined,
            sender_user_id: currentUserId(),
            sender_name: account?.username ?? "You",
            sender_kind: "person",
            content: spans(chat, text),
            attachments: sent.attachments,
            artifacts: sent.library,
            reply_to_message_id: sent.replyTo,
            thread_root_id: sent.threadOf,
            created_at: new Date().toISOString(),
          });
        },

        retry: async (key, id) => {
          const row = get().rows[key]?.find((item) => item.id === id && item.local_delivery_state === "failed");
          if (!row) return;
          await confirmed(key);
          await deliver(key, row);
        },

        discard: (key, id) => {
          settle(key);
          set((state) => ({ rows: { ...state.rows, [key]: (state.rows[key] ?? []).filter((row) => row.id !== id || !row.local_delivery_state) } }));
        },

        edit: async (message, text) => {
          const chat = chatOf(message.chatId);
          if (!chat || message.text === text) return;
          const conversation = conversationIn(message);
          const files = message.library.map((file) => file.id);
          try {
            save(
              conversation
                ? await chatApi.updateConversationMessage(message.spaceId, conversation, message.id, spans(chat, text), files)
                : await chatApi.updateMessage(message.spaceId, message.id, spans(chat, text), files),
            );
          } catch (reason) {
            fail(listOf(message), reason);
            throw reason;
          }
        },

        remove: async (message) => {
          const conversation = conversationIn(message);
          try {
            await (conversation ? chatApi.deleteConversationMessage(message.spaceId, conversation, message.id) : chatApi.deleteMessage(message.spaceId, message.id));
            set((state) => withoutMessage(state, message.id, message.threadOf));
          } catch (reason) {
            fail(listOf(message), reason);
          }
        },

        react: async (message, emoji) => {
          const conversation = conversationIn(message);
          const mine = message.reactions.some((item) => item.emoji === emoji && item.mine);
          const before = lookUp(get(), message.id)?.reactions;
          change(message.id, (row) => ({ ...row, reactions: withReaction(row.reactions, emoji, !mine) }));
          try {
            save(
              conversation
                ? await (mine ? chatApi.removeConversationMessageReaction : chatApi.addConversationMessageReaction)(message.spaceId, conversation, message.id, emoji)
                : await (mine ? chatApi.removeMessageReaction : chatApi.addMessageReaction)(message.spaceId, message.id, emoji),
            );
          } catch (reason) {
            change(message.id, (row) => ({ ...row, reactions: before }));
            fail(listOf(message), reason);
          }
        },

        setPinned: async (message, pinned) => {
          try {
            await (pinned ? chatApi.pinMessage : chatApi.unpinMessage)(message.spaceId, conversationIn(message), message.id);
            await get().loadPins(message.chatId);
          } catch (reason) {
            fail(listOf(message), reason);
          }
        },
      };
    },
    {
      name: "chats",
      version: 2,
      storage: keptOnPhone(),
      partialize: ({ spaces, people, chats, spaceId, drafts }) => ({ spaces, people, chats, spaceId, drafts }) as Store,
    },
  ),
);

/** The newest message of each list this phone has told the server it read. */
const told = new Map<string, number>();

/** The roles of a Space that can be named. The Spaces know them, and they need the chats first. */
export const rolesOf: { current?: (spaceId: string) => Roles } = {};

type Lists = Pick<Store, "rows" | "history" | "single" | "pins" | "threads">;

/** The newest page of a list, put over what was there. A gap in between drops what is older than it. */
function putPage(state: Lists, key: string, page: SpaceMessage[], full: number): Partial<Store> {
  const { messages, keptEarlier } = mergeNewestSpaceMessagePage(state.rows[key] ?? [], page);
  return {
    rows: { ...state.rows, [key]: messages },
    history: { ...state.history, [key]: historyAfterNewestPage(state.history[key], page.length, keptEarlier, full) },
  };
}

const changedIn = (list: SpaceMessage[], id: string, edit: (row: SpaceMessage) => SpaceMessage) =>
  list.some((row) => row.id === id) ? list.map((row) => (row.id === id ? edit(row) : row)) : list;

const changedLists = (lists: Record<string, SpaceMessage[]>, edit: (list: SpaceMessage[]) => SpaceMessage[]) => {
  let same = true;
  const next = Object.fromEntries(
    Object.entries(lists).map(([key, list]) => {
      const edited = edit(list);
      if (edited !== list) same = false;
      return [key, edited];
    }),
  );
  return same ? lists : next;
};

/** A message changed wherever it is kept. */
export function changedRows(state: Lists, id: string, edit: (row: SpaceMessage) => SpaceMessage): Partial<Store> {
  const one = state.single[id];
  return {
    rows: changedLists(state.rows, (list) => changedIn(list, id, edit)),
    pins: changedLists(state.pins, (list) => changedIn(list, id, edit)),
    single: one ? { ...state.single, [id]: edit(one) } : state.single,
    threads: Object.fromEntries(
      Object.entries(state.threads).map(([space, list]) => [space, list.map((item) => (item.root.id === id ? { ...item, root: edit(item.root) } : item))]),
    ),
  };
}

/** The lists without a message that was deleted. */
export function withoutMessage(state: Lists, id: string, threadOf?: string): Partial<Store> {
  noteDeletedSpaceMessage(id);
  const had = lookUp(state, id);
  const rows = changedLists(state.rows, (list) => (list.some((row) => row.id === id) ? list.filter((row) => row.id !== id) : list));
  return {
    // The answer counts under its message only if it wasn't taken off already.
    rows: threadOf && had !== null ? changedLists(rows, (list) => (list.some((row) => row.id === threadOf) ? withoutThreadReply(list, threadOf) : list)) : rows,
    pins: changedLists(state.pins, (list) => (list.some((row) => row.id === id) ? list.filter((row) => row.id !== id) : list)),
    single: { ...state.single, [id]: null },
    threads: Object.fromEntries(Object.entries(state.threads).map(([space, list]) => [space, list.filter((item) => item.root.id !== id)])),
  };
}

/** The lists with a message someone just sent. Lists nobody opened stay unread, so opening them asks for all of it. */
export function withNewMessage(state: Lists, row: SpaceMessage): Partial<Store> {
  const chatId = row.conversation_id || defaultChatId(row.space_id);
  const root = row.thread_root_id;
  const key = root ?? chatId;
  const list = state.rows[key];
  const known = list?.some((item) => item.id === row.id);
  const rows = list ? { ...state.rows, [key]: mergeSpaceMessages(list, [row]) } : state.rows;
  if (!root || known) return { rows };
  const counted = rows[chatId] ? { ...rows, [chatId]: withThreadReply(rows[chatId], row) } : rows;
  return { rows: counted };
}

function withReaction(reactions: SpaceMessage["reactions"] = [], emoji: string, on: boolean) {
  const given = reactions.find((item) => item.emoji === emoji);
  if (!given) return on ? [...reactions, { emoji, count: 1, reacted_by_me: true }] : reactions;
  return reactions
    .map((item) => (item === given ? { ...item, count: item.count + (on ? 1 : -1), reacted_by_me: on } : item))
    .filter((item) => item.count > 0);
}

let cachedRowsRef: Lists["rows"] | null = null;
let cachedPinsRef: Lists["pins"] | null = null;
let cachedThreadsRef: Lists["threads"] | null = null;
let cachedMessageIndex = new Map<string, SpaceMessage>();

function messageIndexOf(state: Lists): Map<string, SpaceMessage> {
  if (
    state.rows === cachedRowsRef &&
    state.pins === cachedPinsRef &&
    state.threads === cachedThreadsRef
  ) {
    return cachedMessageIndex;
  }
  const index = new Map<string, SpaceMessage>();
  for (const list of Object.values(state.threads)) {
    for (const item of list) index.set(item.root.id, item.root);
  }
  for (const list of Object.values(state.pins)) {
    for (const row of list) index.set(row.id, row);
  }
  for (const list of Object.values(state.rows)) {
    for (const row of list) index.set(row.id, row);
  }
  cachedRowsRef = state.rows;
  cachedPinsRef = state.pins;
  cachedThreadsRef = state.threads;
  cachedMessageIndex = index;
  return index;
}

/** A message by its ID from whatever is loaded. Null when it is known to be deleted. */
export function lookUp(state: Lists, id: string): SpaceMessage | null | undefined {
  return messageIndexOf(state).get(id) ?? state.single[id];
}

// Someone else's messages must not stay in memory for the next account.
useAccount.subscribe((state, before) => {
  if (state.account?.id === before.account?.id || !before.account) return;
  told.clear();
  useChats.setState({ spaces: [], people: [], chats: [], rows: {}, history: {}, single: {}, pins: {}, threads: {}, problems: {}, spaceId: "", drafts: {}, typing: {} });
});

export const currentSpaceId = () => useChats.getState().spaceId;
/** The open Space, as the lists have it. */
export const useCurrentSpace = () => useChats((state) => state.spaces.find((space) => space.id === state.spaceId));

export const isDirect = (chat: Chat) => chat.kind === "direct" || chat.kind === "group";
export const unreadIn = (chats: Chat[], mutedSpaces: readonly string[] = []) =>
  chats.reduce((sum, chat) => sum + (chat.muted || mutedSpaces.includes(chat.spaceId) ? 0 : chat.unread), 0);

/** The people in a chat other than the one holding the phone. */
export const othersIn = (chat: Chat, people: Person[]) => {
  const uid = currentUserId();
  return people.filter((person) => person.id !== uid && !person.ownerId && chat.memberIds.includes(person.id));
};

/** What a chat is called: its own name, or the people in it. */
export function chatName(chat: Chat, people: Person[]) {
  if (chat.name) return chat.name;
  const others = othersIn(chat, people);
  return others.length === 1 ? others[0]!.name : others.map((person) => person.name.split(" ")[0]).join(", ");
}

const nothing: SpaceMessage[] = [];

/** What is loaded of a chat, or of a thread by the message it hangs from, oldest first. Nobody the person blocked is in it. */
export function useMessages(key: string) {
  const rows = useChats((state) => state.rows[key]) ?? nothing;
  const blocked = useAccount((state) => state.blocked);
  return useMemo(() => {
    const hidden = new Set(blocked?.map((person) => person.id));
    return (hidden.size ? rows.filter((row) => !row.sender_user_id || !hidden.has(row.sender_user_id)) : rows).map(messageOf);
  }, [blocked, rows]);
}

/** One message by its ID, looked up if it isn't loaded. Null for a deleted one. */
export function useMessage(spaceId: string | undefined, id: string | undefined): Message | null | undefined {
  const row = useChats((state) => (id ? lookUp(state, id) : undefined));
  useEffect(() => {
    if (id && spaceId && row === undefined) void useChats.getState().find(spaceId, id).catch(() => undefined);
  }, [id, row, spaceId]);
  return row && messageOf(row);
}

/** A message in one line: its words without their marks, and what went with it. */
export function messageLine({ text, attachments, library }: Pick<Message, "text" | "attachments" | "library">) {
  const files = [...attachments, ...library];
  const line = files.length === 1 && files[0]!.name ? files[0]!.name : files.length ? `${files.length} ${files.length === 1 ? "file" : "files"}` : "";
  return [text.replace(/[`*]/g, "").replace(/\s+/g, " ").trim(), line].filter(Boolean).join(" · ");
}
