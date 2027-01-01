import { useCallback, useEffect, useRef, useState } from "react";
import { notify } from "@misty-ui/desktop";
import { createBotJobsApi } from "@misty/agent-kit/bots/botJobsApi";
import type { BotApprovalQuestion, BotJobRecord } from "@misty/agent-kit/bots/botJobTypes";
import type { BotThreadRun } from "@misty/agent-kit/bots/botRuns";
import {
  conversationTopic,
  listTurns,
  turnsSince,
  type TurnsPage,
} from "@misty/live/conversation/conversationsApi";
import {
  botRunId,
  cancelQueuedMessage,
  listQueuedMessages,
  queuedMessageTopic,
  sendQueuedMessage,
  type QueuedAttachment,
  type QueuedMessage,
} from "@misty/agent-kit/host/queuedMessages";
import { stopRunFamily } from "@misty/agent-kit/runs/ownerRuns";
import { subscribeAccountEvents } from "@api/accountEvents";
import { apiRequest } from "@api/client/request";
import { signHostRequest } from "@features/account/remoteDevices";
import type { StoredBotRecord } from "@features/agents/sessions";
import { invoke } from "@api/native/invoke";
import { errorText } from "@shared/lib/format";
import { hasTauriInternals } from "@shared/platform/tauri";
import { markSeen, readChat, useBotChats } from "./botChats";
import { useBotControllerStore } from "./botController";
import { savedTurnRuns, type SavedTurn } from "./botThreadTranscript";
import type { BotComputer } from "./useComputers";

const EMPTY_RUNS: BotThreadRun[] = [];
const EMPTY_JOBS: BotJobRecord[] = [];
const EMPTY_QUESTIONS: BotApprovalQuestion[] = [];
const EMPTY_QUEUE: QueuedMessage[] = [];

/** Why a Bot can only be read right now. */
export const offlineLine = (name: string, computer: string) =>
  computer
    ? `${computer} is off, so ${name} is offline. You can send when it is back on.`
    : `${name} has no computer. Choose one in its settings.`;

const tellError = (message: string) => notify({ tone: "error", message });

/** Runs one read at a time, and once more when something changed meanwhile. */
function oneAtATime(read: () => Promise<void>) {
  let reading = false;
  let again = false;
  const run = async () => {
    if (reading) {
      again = true;
      return;
    }
    reading = true;
    await read().catch(() => undefined);
    reading = false;
    if (again) {
      again = false;
      void run();
    }
  };
  return () => void run();
}

const oldestOf = ({ turns, hasMore }: TurnsPage) => (hasMore ? (turns[0]?.run.id ?? "") : "");

/** Keeps a conversation's turns, jobs, questions and waiting messages current while it is open. */
function useFollowedChat(bot: StoredBotRecord, chatId: string) {
  const { botId, account } = bot;
  // The oldest turn that was read, as long as the server has more before it.
  const [oldest, setOldest] = useState("");
  useEffect(() => {
    if (!chatId || !account) return;
    let stopped = false;
    let change = 0;
    const store = useBotControllerStore.getState();
    const jobsApi = createBotJobsApi(apiRequest);
    const here = (item: { session_id: string }) => item.session_id === chatId;
    const turns = oneAtATime(async () => {
      const first = !change;
      const page = first
        ? await listTurns(apiRequest, chatId)
        : await turnsSince(apiRequest, chatId, change);
      if (stopped) return;
      if (first) setOldest(oldestOf(page));
      change = Math.max(change, page.change);
      store.showSavedTurns(chatId, page.turns);
    });
    const jobs = oneAtATime(async () => {
      const rows = await jobsApi.listJobs(botId, { limit: 50 });
      if (!stopped) store.setJobs(chatId, rows.filter(here));
    });
    const questions = oneAtATime(async () => {
      const rows = await jobsApi.listQuestions({ botId, state: "pending" });
      if (!stopped) store.setQuestions(chatId, rows.filter(here));
    });
    const queue = oneAtATime(async () => {
      const rows = await listQueuedMessages(apiRequest, { session: chatId });
      if (!stopped) store.setQueue(chatId, rows);
    });
    const all = () => [turns, jobs, questions, queue].forEach((read) => read());
    all();
    const stop = subscribeAccountEvents(account, ({ topic, id }) => {
      if (topic === "reset") all();
      else if (topic === conversationTopic && id === chatId) turns();
      else if (topic === queuedMessageTopic && id === chatId) queue();
      else if (topic === "bot_job") jobs();
      else if (topic === "bot_question") questions();
    });
    window.addEventListener("online", all);
    return () => {
      stopped = true;
      window.removeEventListener("online", all);
      stop();
    };
  }, [account, botId, chatId]);

  // A Bot from before conversations kept its first one on this computer.
  const first = chatId === bot.sessionId;
  const latest = useRef(bot);
  latest.current = bot;
  useEffect(() => {
    if (!first || !hasTauriInternals()) return;
    void invoke<SavedTurn[]>("bot_turns_list", { sessionId: chatId })
      .then((saved) => {
        if (saved.length)
          useBotControllerStore
            .getState()
            .seedBotRuns(chatId, savedTurnRuns(latest.current, saved));
      })
      .catch(() => undefined);
  }, [chatId, first]);

  const loadOlder = useCallback(async () => {
    if (!oldest) return;
    const page = await listTurns(apiRequest, chatId, oldest);
    useBotControllerStore.getState().showSavedTurns(chatId, page.turns);
    setOldest(oldestOf(page));
  }, [chatId, oldest]);
  return { hasOlder: Boolean(oldest), loadOlder };
}

/** Opening a chat reads it, also what arrives while it is open and in front. */
function useReadMark(chatId: string) {
  const unread = useBotChats(
    (state) => state.chats.find((chat) => chat.id === chatId)?.unread ?? false,
  );
  useEffect(() => {
    useBotChats.setState({ openChat: chatId });
    return () => useBotChats.setState({ openChat: "" });
  }, [chatId]);
  // That it finished or got stuck is news only until its chat is opened.
  const news = useBotChats((state) =>
    state.waiting.find(
      (item) =>
        item.conversation_id === chatId && (item.kind === "finished" || item.kind === "failed"),
    ),
  );
  useEffect(() => {
    if (!chatId || (!unread && !news)) return;
    const read = () => {
      if (!document.hasFocus()) return;
      if (unread) void readChat(chatId);
      if (news) markSeen(news);
    };
    read();
    window.addEventListener("focus", read);
    return () => window.removeEventListener("focus", read);
  }, [chatId, news, unread]);
}

/**
 * The chat with a Bot. Its messages wait on the server and are read by the Bot's one computer: a message sent
 * while it works is read after the job, or at once when it is told now.
 */
export function useBotChat(bot: StoredBotRecord, chatId: string, computer: BotComputer) {
  const { hasOlder, loadOlder } = useFollowedChat(bot, chatId);
  useReadMark(chatId);
  const thread = useBotControllerStore((state) => state.threads[chatId]);
  const jobs = useBotControllerStore((state) => state.jobs[chatId]) ?? EMPTY_JOBS;
  const questions = useBotControllerStore((state) => state.questions[chatId]) ?? EMPTY_QUESTIONS;
  const queue = useBotControllerStore((state) => state.queues[chatId]) ?? EMPTY_QUEUE;
  const stopping = useBotControllerStore((state) => state.stopping[chatId] ?? null);
  const runs = thread?.runs ?? EMPTY_RUNS;
  const activeRunId = thread?.activeRunId ?? null;
  const shown = new Set(runs.map((entry) => entry.run.id));
  const waiting = queue.filter(
    (message) => message.state === "waiting" && !shown.has(botRunId(message.id)),
  );

  const send = useCallback(
    async (words: string, options: { now?: boolean; attachments?: QueuedAttachment[] } = {}) => {
      const text = words.trim();
      if (!text) return false;
      // Its computer reads the other commands. This one would look like a job that never starts.
      if (/^\/stop$/i.test(text) && !useBotControllerStore.getState().threads[chatId]?.activeRunId) {
        tellError("Nothing is running.");
        return true;
      }
      if (!computer.online) {
        tellError(offlineLine(bot.name, computer.name));
        return false;
      }
      try {
        const working = Boolean(useBotControllerStore.getState().threads[chatId]?.activeRunId);
        const id = await sendQueuedMessage(apiRequest, signHostRequest, {
          op: "bot.message",
          computerId: computer.id,
          args: {
            session: chatId,
            bot_id: bot.botId,
            text,
            ...(options.attachments?.length ? { attachments: options.attachments } : {}),
            ...(options.now && working ? { interrupt_now: true } : {}),
          },
        });
        const store = useBotControllerStore.getState();
        if (!working) {
          store.showSentRun(chatId, {
            id: botRunId(id),
            request_id: id,
            owner_user_id: bot.account,
            actor_kind: "human",
            session_id: chatId,
            device_id: computer.id,
            prompt: text,
            created_at: new Date().toISOString(),
          });
        }
        void listQueuedMessages(apiRequest, { session: chatId })
          .then((rows) => store.setQueue(chatId, rows))
          .catch(() => undefined);
        return true;
      } catch (reason) {
        tellError(errorText(reason));
        return false;
      }
    },
    [bot.account, bot.botId, bot.name, chatId, computer.id, computer.name, computer.online],
  );

  const takeBack = useCallback(
    async (message: QueuedMessage) => {
      const store = useBotControllerStore.getState();
      store.setQueue(
        chatId,
        (store.queues[chatId] ?? []).filter((item) => item.id !== message.id),
      );
      await cancelQueuedMessage(apiRequest, message.id);
    },
    [chatId],
  );

  const tellNow = useCallback(
    async (message: QueuedMessage) => {
      try {
        await takeBack(message);
      } catch (reason) {
        tellError(errorText(reason));
        return;
      }
      await send(message.text, { now: true, attachments: message.attachments });
    },
    [send, takeBack],
  );

  const stop = useCallback(async () => {
    if (!activeRunId) return;
    const store = useBotControllerStore.getState();
    store.setStopping(chatId, activeRunId);
    try {
      await stopRunFamily(apiRequest, activeRunId);
    } catch (reason) {
      store.setStopping(chatId, null);
      tellError(errorText(reason));
    }
  }, [activeRunId, chatId]);

  return {
    runs,
    jobs,
    questions,
    waiting,
    hasOlder,
    loadOlder,
    activeRunId,
    stopping: Boolean(activeRunId) && stopping === activeRunId,
    send,
    takeBack: (message: QueuedMessage) =>
      void takeBack(message).catch((reason: unknown) => tellError(errorText(reason))),
    tellNow: (message: QueuedMessage) => void tellNow(message),
    stop: () => void stop(),
  };
}
