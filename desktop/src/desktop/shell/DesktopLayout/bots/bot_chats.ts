import { useEffect } from "react";
import { create } from "zustand";
import { notify } from "@misty/ui";
import {
  botConversationTopic,
  hasNews,
  listBotConversations,
  readBotConversation,
  type BotConversation,
} from "@misty/work/bots/bot_conversations";
import { listWaiting, seenWaiting, waitingTopic, type WaitingItem } from "@misty/work/bots/waiting";
import { subscribeAccountEvents } from "@/api/account_events";
import { apiRequest } from "@/api/client/request";
import { parseBotWorkspaceId, useBotsStore } from "@/features/sessions";
import { invoke } from "@/native/invoke";
import { useDoNotDisturb } from "@/shared/lib/do_not_disturb";
import { errorText } from "@/shared/lib/format";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { ensureLeadBot } from "./bot_cards";
import { computerOf, useComputers } from "./use_computers";

interface BotChatsState {
  chats: BotConversation[];
  waiting: WaitingItem[];
  loaded: boolean;
  error: string;
  /** The conversation on screen, which needs no notice. */
  openChat: string;
}

const empty: BotChatsState = { chats: [], waiting: [], loaded: false, error: "", openChat: "" };

export const useBotChats = create<BotChatsState>(() => empty);

const { setState, getState } = useBotChats;

/** Where the Bots page is, for the notices and links that open one. */
const botsRoute = "/bots";

export const isBotsRoute = (route: string | undefined) => route?.split(/[?#]/)[0] === botsRoute;

/** Where a Bot, what it does for a group, making one, or what an agent asked opens. */
export function botsPath(
  open: { bot?: string; chat?: string; making?: boolean; waiting?: string } = {},
): string {
  const query = new URLSearchParams();
  if (open.bot) query.set("bot", open.bot);
  if (open.chat) query.set("chat", open.chat);
  if (open.making) query.set("new", "1");
  if (open.waiting) query.set("waiting", open.waiting);
  return `${botsRoute}${query.size ? `?${query.toString()}` : ""}`;
}

/** What a Bot's address points at. */
export function botsPlace(route: string) {
  const query = new URLSearchParams(route.split("?")[1]?.split("#")[0] ?? "");
  return {
    bot: query.get("bot") ?? "",
    chat: query.get("chat") ?? "",
    making: query.get("new") === "1",
    waiting: query.get("waiting") ?? "",
  };
}

/** The address of a Bot that a saved tab or link still has as a workspace. */
export function oldBotRoute(route: string): string | undefined {
  const query = new URLSearchParams(route.split("?")[1]?.split("#")[0] ?? "");
  const bot = query.get("bot") || parseBotWorkspaceId(query.get("workspace"));
  return bot ? botsPath({ bot }) : undefined;
}

const put = (chat: BotConversation) =>
  setState(({ chats }) => ({
    chats: chats.some((item) => item.id === chat.id)
      ? chats.map((item) => (item.id === chat.id ? chat : item))
      : [chat, ...chats],
  }));

export async function refreshChats(): Promise<void> {
  try {
    setState({ chats: await listBotConversations(apiRequest), loaded: true, error: "" });
  } catch (error) {
    setState({ loaded: true, error: errorText(error) });
  }
}

export async function refreshWaiting(): Promise<WaitingItem[]> {
  const waiting = await listWaiting(apiRequest);
  setState({ waiting });
  return waiting;
}

export async function readChat(id: string): Promise<void> {
  try {
    put(await readBotConversation(apiRequest, id));
  } catch (error) {
    notify({ tone: "error", message: errorText(error) });
  }
}

export function markSeen(item: WaitingItem): void {
  setState(({ waiting }) => ({ waiting: waiting.filter(({ id }) => id !== item.id) }));
  void seenWaiting(apiRequest, item.id).catch(() => refreshWaiting().catch(() => undefined));
}

const noticeWords: Record<WaitingItem["kind"], string> = {
  question: "is waiting for you",
  sign_in: "needs you to sign in",
  finished: "is done",
  failed: "is stuck",
};

/** Says that a Bot finished, got stuck or needs its owner. */
function tell(item: WaitingItem): void {
  const bot = useBotsStore.getState().botsById[item.bot_id];
  if (!bot || useDoNotDisturb.getState().value) return;
  const focused = document.hasFocus();
  if (focused && getState().openChat === item.conversation_id) return;
  const title = `${bot.name} ${noticeWords[item.kind]}`;
  const route = botsPath({ bot: item.bot_id, chat: item.conversation_id });
  if (focused || !hasTauriInternals()) {
    notify({
      id: `bot-${item.id}`,
      message: item.title ? `${title}: ${item.title}` : title,
      action: { label: "Open", onSelect: () => requestOpenRoute(route) },
    });
    return;
  }
  void invoke("chat_message_notify", {
    messageId: `bot:${item.id}`,
    title,
    body: item.title,
    route,
  }).catch(() => undefined);
}

/** Keeps the owner's conversations with Bots and what waits for them current, whatever page is open. */
export function useBotChatsSync(account: string, signedIn: boolean): void {
  useEffect(() => {
    setState(empty);
    if (!signedIn || !account) return;
    let known: Set<string> | null = null;
    let reading = false;
    let again = false;
    const waiting = async () => {
      if (reading) {
        again = true;
        return;
      }
      reading = true;
      try {
        const items = await refreshWaiting();
        const before = known;
        known = new Set(items.map((item) => item.id));
        if (before) items.filter((item) => !before.has(item.id)).forEach(tell);
      } catch {
        // The next event or coming back online reads it again.
      } finally {
        reading = false;
        if (again) {
          again = false;
          void waiting();
        }
      }
    };
    const all = () => {
      void refreshChats();
      void waiting();
    };
    all();
    const stop = subscribeAccountEvents(account, ({ topic }) => {
      if (topic === "reset") all();
      else if (topic === botConversationTopic) void refreshChats();
      else if (topic === waitingTopic || topic === "bot_question") void waiting();
    });
    window.addEventListener("online", all);
    return () => {
      window.removeEventListener("online", all);
      stop();
    };
  }, [account, signedIn]);

  const computers = useComputers();
  const { currentId } = computers;
  const confirmed = computers.computers.some(
    (item) => item.device_id === currentId && item.confirmed_at,
  );
  const online = computerOf(computers, currentId).online;
  const botsReady = useBotsStore((state) => state.hydrated && state.account === account);
  useEffect(() => {
    if (!signedIn || !account || !currentId || !confirmed || !online || !botsReady) return;
    if (!hasTauriInternals()) return;
    void ensureLeadBot(account, computers.computers, currentId).catch(() => undefined);
    // Its agents may be signed in later, which changes the list of computers.
  }, [account, botsReady, computers.computers, confirmed, currentId, online, signedIn]);
}

/** How many chats have something new or wait for the owner. */
export const useBotsCount = () =>
  useBotChats(
    ({ chats }) =>
      chats.filter((chat) => hasNews(chat) || (!chat.archived_at && chat.state === "waiting"))
        .length,
  );
