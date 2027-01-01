import { listTurns, saveConversation, type ConversationChange } from "@misty/agent-kit/conversation/conversationsApi";
import { botRunId, cancelQueuedMessage, type QueuedAttachment } from "@misty/agent-kit/host/queuedMessages";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { NoAnswer } from "../../modules/session";
import { keptOnPhone } from "./kept";
import { reasonOf } from "./reason";
import { sendMessage } from "./sendMessage";
import { server, ServerError } from "./server";
import { newId } from "./turnEvents";

type Outgoing = Parameters<typeof sendMessage>[0];

/** A message that was written here and that the server hasn't said it has. */
export type Unsent = {
  /** Made before the first try and used in each one. The server and the computer run the same ID only once. */
  id: string;
  conversationId: string;
  message: Outgoing;
  createdAt: string;
  /** The computer the chat was on when this was written. */
  from: string;
  /** The chat begins with this message, so it is saved first. */
  begin?: ConversationChange;
  /** It was sent and nothing came back, so the server may have it. */
  tried?: boolean;
  /** The person took it back while the server may have it. It is gone once the server knows too. */
  removed?: boolean;
  /** Why it isn't sent by itself any more. */
  problem?: string;
};

type UnsentStore = { items: Unsent[] };

/** What waits for a connection. It is written down before the first try, so closing Misty doesn't lose it. */
export const useUnsent = create<UnsentStore>()(persist(() => ({ items: [] as Unsent[] }), { name: "unsent", storage: keptOnPhone() }));

/** A computer remembers what it ran for fifteen days. After that a second try could run the same message again. */
const SURE_FOR_MS = 14 * 24 * 60 * 60_000;

const gone = "This chat was deleted, so nothing was sent.";

const itemOf = (id: string) => useUnsent.getState().items.find((item) => item.id === id);
const change = (id: string, next: Partial<Unsent>) =>
  useUnsent.setState(({ items }) => ({ items: items.map((item) => (item.id === id ? { ...item, ...next } : item)) }));
export const dropUnsent = (id: string) => useUnsent.setState(({ items }) => ({ items: items.filter((item) => item.id !== id) }));

export function keepUnsent(item: Omit<Unsent, "id" | "createdAt">): string {
  const id = newId();
  useUnsent.setState(({ items }) => ({ items: [...items, { ...item, id, createdAt: new Date().toISOString() }] }));
  return id;
}

export const textOfUnsent = ({ message }: Unsent) => message.args.text;
export const filesOfUnsent = ({ message }: Unsent): QueuedAttachment[] => message.args.attachments ?? [];

/** Whether nobody can say if this arrived, or it only has to wait a little. Everything else is a real no. */
function comesLater(reason: unknown) {
  if (reason instanceof NoAnswer) return reason.why !== "invalid";
  return reason instanceof ServerError && (reason.status === 0 || reason.status === 401 || reason.status === 408 || reason.status === 429 || reason.status >= 500);
}

/** Its turn is in the chat, so it arrived in a try that got no answer. */
async function ranAlready({ id, conversationId }: Unsent) {
  const { turns } = await listTurns(server, conversationId);
  return turns.some((turn) => turn.run.id.endsWith(botRunId(id)));
}

export type ChatNow = "here" | "archived" | "gone" | { movedTo: string };

/** Sends one. Answers whether what comes after it in its chat can go now. */
async function deliver(item: Unsent, chat: ChatNow): Promise<boolean> {
  const { id, conversationId, begin, message } = item;
  const refuse = (problem: string) => {
    change(id, { problem });
    return true;
  };
  if (chat === "gone") return refuse(gone);
  if (chat === "archived") return refuse("This chat was archived, so nothing was sent.");
  if (chat !== "here") return refuse(`This chat works on ${chat.movedTo} now, so nothing was sent.`);
  if (item.tried && Date.now() - Date.parse(item.createdAt) > SURE_FOR_MS) return refuse("This waited too long to be sure that it runs only once.");
  try {
    if (begin) {
      if (!(await saveConversation(server, conversationId, begin, 0))) return refuse(gone);
      change(id, { begin: undefined });
    }
    // It was taken back, or another account was opened, while the chat was saved.
    if (!itemOf(id) || itemOf(id)?.removed) return true;
    change(id, { tried: true });
    await sendMessage({ ...message, id });
  } catch (reason) {
    if (comesLater(reason)) return false;
    try {
      if (item.tried && (await ranAlready(item))) {
        dropUnsent(id);
        return true;
      }
    } catch (unread) {
      if (comesLater(unread)) return false;
    }
    return refuse(reason instanceof ServerError && reason.status === 404 ? gone : reasonOf(reason));
  }
  // A message that was taken back while it was on its way stays until the server has heard that too.
  if (!itemOf(id)?.removed) dropUnsent(id);
  return true;
}

/** Takes back at the server what the person took back here. */
async function takeBack({ id }: Unsent) {
  try {
    await cancelQueuedMessage(server, id);
  } catch (reason) {
    if (comesLater(reason)) return false;
  }
  dropUnsent(id);
  return true;
}

/** One chat is sent from in one place at a time, so its messages keep their order. */
const sending = new Map<string, Promise<boolean>>();
function inTurn(conversationId: string, work: () => Promise<boolean>): Promise<boolean> {
  const next = (sending.get(conversationId) ?? Promise.resolve(true)).then(work).catch(() => false);
  sending.set(conversationId, next);
  void next.then(() => {
    if (sending.get(conversationId) === next) sending.delete(conversationId);
  });
  return next;
}

/** Sends what waits in a chat, in order. Answers whether everything got an answer. */
export const flushUnsent = (conversationId: string, chatOf: (item: Unsent) => ChatNow): Promise<boolean> =>
  inTurn(conversationId, async () => {
    for (const { id } of useUnsent.getState().items.filter((item) => item.conversationId === conversationId)) {
      const item = itemOf(id);
      if (!item || (item.problem && !item.removed)) continue;
      if (!(await (item.removed ? takeBack(item) : deliver(item, chatOf(item))))) return false;
    }
    return true;
  });

/** Takes a message back. One the server may have already is taken back there too, now or once it can be reached. */
export function removeUnsent(id: string) {
  const item = itemOf(id);
  if (!item) return;
  if (!item.tried) return dropUnsent(id);
  change(id, { removed: true });
  // After a try that is still on its way. Otherwise the server could hear of this first and then run the message.
  void inTurn(item.conversationId, async () => (itemOf(id) ? takeBack(item) : true));
}

/** Lets one that was refused be sent again. */
export const retryUnsent = (id: string) =>
  useUnsent.setState(({ items }) => ({
    items: items.map((item) => {
      if (item.id !== id) return item;
      const { problem: _, ...again } = item;
      // Nothing remembers the old ID any more, and the person says it should run now.
      return Date.now() - Date.parse(item.createdAt) > SURE_FOR_MS ? { ...again, id: newId(), createdAt: new Date().toISOString(), tried: undefined } : again;
    }),
  }));

/** What of a chat isn't sent yet, or of every chat. */
export function useUnsentOf(conversationId?: string) {
  const items = useUnsent((state) => state.items);
  return items.filter((item) => !item.removed && (!conversationId || item.conversationId === conversationId));
}
