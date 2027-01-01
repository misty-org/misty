import { useEffect } from "react";
import { create } from "zustand";
import { notify } from "@misty-ui/desktop";
import {
  botConversationTopic,
  hasNews,
  listBotConversations,
  readBotConversation,
  type BotConversation,
} from "@misty/agent-kit/bots/botConversations";
import { listWaiting, seenWaiting, waitingTopic, type WaitingItem } from "@misty/agent-kit/bots/waiting";
import { subscribeAccountEvents } from "@api/accountEvents";
import { apiRequest } from "@api/client/request";
import { useBotsStore } from "@features/agents/sessions";
import { invoke } from "@api/native/invoke";
import { recordNotification } from "@features/settings/notifications";
import { severityEnabledForHost } from "@shared/lib/notificationPreferences";
import { useDoNotDisturb } from "@shared/lib/doNotDisturb";
import { errorText } from "@shared/lib/format";
import { requestOpenRoute } from "@shared/lib/openRoute";
import { hasTauriInternals } from "@shared/platform/tauri";
import { ensureLeadBot } from "./botCards";
import { computerOf, useComputers } from "./useComputers";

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
  open: {
    bot?: string;
    chat?: string;
    making?: boolean;
    waiting?: string;
    seedTitle?: string;
    fromThread?: string;
    seedJob?: string;
  } = {},
): string {
  const query = new URLSearchParams();
  if (open.bot) query.set("bot", open.bot);
  if (open.chat) query.set("chat", open.chat);
  if (open.making) query.set("new", "1");
  if (open.waiting) query.set("waiting", open.waiting);
  if (open.seedTitle) query.set("seed_title", open.seedTitle);
  if (open.fromThread) query.set("from_thread", open.fromThread);
  if (open.seedJob) query.set("seed_job", open.seedJob);
  return `${botsRoute}${query.size ? `?${query.toString()}` : ""}`;
}

/** What a Bot's address points at. */
export function botsPlace(route: string) {
  const query = new URLSearchParams(route.split("?")[1]?.split("#")[0] ?? "");
  const seedTitle = query.get("seed_title") ?? "";
  const fromThread = query.get("from_thread") ?? "";
  const seedJob = query.get("seed_job") ?? query.get("bot_idea") ?? "";
  return {
    bot: query.get("bot") ?? "",
    chat: query.get("chat") ?? "",
    making:
      query.get("new") === "1" ||
      query.get("making") === "1" ||
      Boolean(seedTitle || fromThread || seedJob),
    waiting: query.get("waiting") ?? "",
    seedTitle,
    fromThread,
    seedJob,
  };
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
  if (!bot) return;
  const focused = document.hasFocus();
  if (focused && getState().openChat === item.conversation_id) return;
  const title = `${bot.name} ${noticeWords[item.kind]}`;
  const route = botsPath({ bot: item.bot_id, chat: item.conversation_id });
  const severity =
    item.kind === "failed" ? "failure" : item.kind === "finished" ? "done" : "needs_action";
  recordNotification({
    dedupeKey: `bot:${item.id}:${item.kind}`,
    severity,
    source: "bot",
    title,
    body: item.title,
    route,
    botId: item.bot_id,
    hostName: bot.deviceName || undefined,
    playSound: true,
  });
  if (useDoNotDisturb.getState().value || !severityEnabledForHost(severity)) return;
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
