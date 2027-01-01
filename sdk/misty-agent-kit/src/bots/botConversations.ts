import type { ServerRequest } from "@misty/live/conversation/conversationsApi";
import { wireMaybe, wireOf, wireText } from "@misty/core/wireFields";
import { makeBotId } from "./botRecords";

/** The account event that says one of the owner's conversations with a Bot changed. */
export const botConversationTopic = "bot_conversations";

export type BotConversationState = "idle" | "working" | "waiting" | "failed";

/**
 * What the owner and a Bot talk about. A Bot has one chat, the thread its record names, and one more for each group it is
 * in. Its id is also its turns' and its queue's session.
 */
export interface BotConversation {
  id: string;
  bot_id: string;
  /** The group of Bots it belongs to. What the Bot reports is posted there. */
  group_id: string;
  title: string;
  last_text: string;
  last_from: "you" | "bot";
  last_at: string;
  unread: boolean;
  state: BotConversationState;
  created_at: string;
  archived_at: string | null;
}

const states: readonly BotConversationState[] = ["idle", "working", "waiting", "failed"];

export function botConversationOf(value: unknown): BotConversation {
  const raw = wireOf(value);
  const created = wireText(raw.created_at);
  return {
    id: wireText(raw.id),
    bot_id: wireText(raw.bot_id),
    group_id: wireText(raw.group_id),
    title: wireText(raw.title),
    last_text: wireText(raw.last_text),
    last_from: raw.last_from === "bot" ? "bot" : "you",
    last_at: wireText(raw.last_at) || created,
    unread: raw.unread === true,
    state: states.find((state) => state === raw.state) ?? "idle",
    created_at: created,
    archived_at: wireMaybe(raw.archived_at),
  };
}

const path = "/me/bot-conversations";
const send = (method: string, body: unknown) => ({ method, body: JSON.stringify(body) });

export async function listBotConversations(request: ServerRequest): Promise<BotConversation[]> {
  const answer = await request<{ conversations?: unknown[] }>(path);
  return (answer.conversations ?? []).map(botConversationOf);
}

export const makeConversationId = () => makeBotId("bconv");

/** The one chat with a Bot. */
export const openBotConversation = async (
  request: ServerRequest,
  botId: string,
): Promise<BotConversation> =>
  botConversationOf(await request(path, send("POST", { bot_id: botId })));

/** The one conversation a Bot has for a group. It is made the first time. */
export const startGroupConversation = async (
  request: ServerRequest,
  input: { group_id: string; bot_id: string },
): Promise<BotConversation> =>
  botConversationOf(await request(path, send("POST", { id: makeConversationId(), ...input })));

/** Takes the mark of something new off a conversation. */
export const readBotConversation = async (
  request: ServerRequest,
  id: string,
): Promise<BotConversation> =>
  botConversationOf(
    await request(`${path}/${encodeURIComponent(id)}`, send("PATCH", { read: true })),
  );

/** What the list shows for a Bot: its one chat, and the state that needs the owner most, also from its groups. */
export function botSummary(all: readonly BotConversation[], botId: string) {
  const own = all.filter((item) => item.bot_id === botId && !item.archived_at);
  const has = (state: BotConversationState) => own.some((item) => item.state === state);
  const state: BotConversationState = has("waiting")
    ? "waiting"
    : has("working")
      ? "working"
      : has("failed")
        ? "failed"
        : "idle";
  const chat = own.find((item) => !item.group_id);
  return { chat, state, unread: chat?.unread ?? false };
}

/** Whether there is something new to read in it. What a Bot says for a group is read in the group. */
export const hasNews = (chat: BotConversation) =>
  chat.unread && !chat.group_id && !chat.archived_at;
