import { parseBotWorkspaceId } from "@misty/agent-kit/bots/botIdentity";
import { expandWorkflowSkillPrompt } from "@misty/agent-kit/composer/workflowSkills";
import { changeConversation, deleteConversation, listConversations, listTurns } from "@misty/agent-kit/conversation/conversationsApi";
import type { EngineId } from "@misty/agent-kit/engines/engineNames";
import {
  hostRemoteTurnAnswer,
  hostSteerTurn,
  hostStopTurn,
} from "@misty/agent-kit/host/hostRequests";
import type { ApprovalPolicyMode, RequestAnswer } from "@misty/agent-kit/host/hostTypes";
import {
  cancelQueuedMessage,
  listQueuedMessages,
  reorderQueuedMessages,
  type MessageRequest,
  type QueuedMessage,
} from "@misty/agent-kit/host/queuedMessages";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { reasonOf } from "./reason";
import { useDeviceTrust } from "./deviceTrustStore";
import { keptOnPhone } from "./kept";
import { server, ServerError } from "./server";
import { liveTurn, newId, newTurn } from "./turnEvents";
import type { Computer, Conversation, Workspace } from "./types";
import { dropUnsent, flushUnsent, keepUnsent, useUnsent, type ChatNow, type Unsent } from "./unsentStore";

/** What the person sends. Settings that are left out stay as they are in the conversation. */
export type Message = Omit<MessageRequest, "session"> & {
  /** Optional explicit computer override (e.g. chosen inline from the reachable-only device picker). */
  deviceId?: string;
  /** A Bot reads it at once instead of after its job. */
  interrupt?: boolean;
};

export function blankConversation(
  id: string,
  workspaceId: string,
  computerId: string,
  engine: EngineId,
  title = "",
): Conversation {
  const iso = new Date().toISOString();
  return {
    id,
    workspace_id: workspaceId,
    device_id: computerId,
    engine_id: engine,
    title,
    status: "idle",
    revision: 0,
    created_at: iso,
    updated_at: iso,
    turns: [],
    queued: [],
  };
}

type Store = {
  computers: Computer[];
  workspaces: Workspace[];
  conversations: Conversation[];
  /** The ones that left the list. Their turns aren't kept. */
  archived: Conversation[];
  loaded: boolean;
  problem?: string;
  /** Loads computers, conversations, and queued messages from the server. */
  loadAll: () => Promise<void>;
  loadComputers: () => Promise<void>;
  /** Loads the conversations and what waits in them, without the computers. */
  loadList: () => Promise<void>;
  /** Reads the conversation's turns & waiting messages from the server. */
  load: (id: string) => Promise<void>;
  /** Reads the turns before the ones that are here. */
  loadOlder: (id: string) => Promise<void>;
  /** Answers what an agent waits for. Throws when its computer can't be reached. */
  answer: (id: string, runId: string, requestId: string, answer: RequestAnswer) => Promise<void>;
  /** Tells a running agent something more. */
  steer: (id: string, text: string) => Promise<void>;
  /**
   * Starts the next turn or queues it for the explicitly chosen computer. Without a connection the message is kept and
   * goes out by itself later. Throws when it was refused.
   */
  send: (id: string, message: Message) => Promise<void>;
  /** Sends what was kept, in one conversation or in all of them. */
  sendKept: (id?: string) => Promise<void>;
  /** Takes back a message that still waits. */
  unsend: (id: string, messageId: string) => Promise<void>;
  /** Moves a waiting message to another explicitly chosen reachable computer (withdraw & re-sign). */
  moveWaitingToDevice: (id: string, messageId: string, targetDeviceId: string) => Promise<void>;
  /** Tells the running agent a waiting message now, instead of when it is done. */
  steerWaiting: (id: string, messageId: string) => Promise<void>;
  /** Puts the messages that wait in another order. */
  reorder: (id: string, messageIds: readonly string[]) => Promise<void>;
  /** Honestly stops the active run on its computer. `force` ends the agent's process when it doesn't answer. */
  stop: (id: string, force?: boolean) => Promise<void>;
  /** Records a locally initiated scheduled/automation prompt until server turns sync. */
  ran: (id: string, prompt: string) => void;
  /** `threadId` is the thread of the workspace it belongs to. `id` is one the computer was already told about. */
  start: (input: { message: Message; workspaceId: string; engine: EngineId; threadId?: string; id?: string; title?: string }) => string;
  rename: (id: string, title: string) => Promise<void>;
  /** Takes a conversation off the list, on every device. */
  archive: (id: string) => Promise<void>;
  restore: (id: string) => Promise<void>;
  remove: (id: string) => Promise<void>;
  /** Drops a computer that was revoked, with what only it could show. */
  removeComputer: (computerId: string) => void;
};

/** How long to wait before what was kept is tried again while the app stays open. */
const firstWait = 5_000;
const longestWait = 60_000;
let wait = firstWait;
let trying: ReturnType<typeof setTimeout> | undefined;

const COMPUTER_PLATFORMS = new Set(["macos", "windows", "linux"]);

/** Everything Work screens read, backed by the authenticated Misty server and kept on phone for offline read-only display. */
export const useStore = create<Store>()(
  persist(
    (set, get) => {
      const change = (id: string, edit: (conversation: Conversation) => Partial<Conversation>) =>
        set((state) => ({
          conversations: state.conversations.map((item) => (item.id === id ? { ...item, ...edit(item) } : item)),
        }));
      const find = (id: string) => get().conversations.find((item) => item.id === id);
      const computerOf = (id: string) => get().computers.find((item) => item.id === find(id)?.device_id);

      const syncDevices = async () => {
        await useDeviceTrust.getState().load();
        const trusted = useDeviceTrust.getState().devices;
        const computers: Computer[] = trusted
          .filter((device) => COMPUTER_PLATFORMS.has(device.platform) && !device.revoked_at)
          .map((device) => ({
            id: device.device_id,
            name: device.name || device.device_id,
            online: Boolean(device.host_online || device.online),
            lastSeen: device.last_seen_at,
            main: device.main,
          }));
        set({ computers });
      };

      const refreshQueued = async (sessionId: string) => {
        const queued = await listQueuedMessages(server, { session: sessionId });
        change(sessionId, () => ({ queued }));
      };

      /** Whether a message that was kept can still go where it was written for. */
      const chatNow = ({ conversationId, message, from }: Unsent): ChatNow => {
        const chat = find(conversationId);
        if (!chat) return get().archived.some((item) => item.id === conversationId) ? "archived" : get().loaded ? "gone" : "here";
        const now = chat.device_id;
        if (!now || now === message.computerId || now === from) return "here";
        return { movedTo: get().computers.find((item) => item.id === now)?.name ?? "another computer" };
      };

      const tryLater = () => {
        if (trying) return;
        trying = setTimeout(() => {
          trying = undefined;
          void get().sendKept();
        }, wait);
        wait = Math.min(wait * 2, longestWait);
      };

      const flush = async (id: string) => {
        const answered = await flushUnsent(id, chatNow);
        if (!answered) return tryLater();
        wait = firstWait;
        await refreshQueued(id).catch(() => undefined);
        void get().load(id);
      };

      /** Keeps a message, tries it at once, and throws it back when it was refused. */
      const deliver = async (id: string, message: Unsent["message"], from: string) => {
        const kept = keepUnsent({ conversationId: id, message, from });
        await flush(id);
        const refused = useUnsent.getState().items.find((item) => item.id === kept)?.problem;
        if (!refused) return;
        dropUnsent(kept);
        throw new Error(refused);
      };

      return {
        computers: [],
        workspaces: [],
        conversations: [],
        archived: [],
        loaded: false,
        problem: undefined,

        loadComputers: syncDevices,

        loadAll: async () => {
          await Promise.all([syncDevices(), get().loadList()]);
        },

        loadList: async () => {
          set({ problem: undefined });
          try {
            const [rows, queuedAll] = await Promise.all([
              listConversations(server),
              listQueuedMessages(server).catch(() => [] as QueuedMessage[]),
            ]);
            const bySession = new Map<string, QueuedMessage[]>();
            for (const msg of queuedAll) {
              const list = bySession.get(msg.sessionId) ?? [];
              list.push(msg);
              bySession.set(msg.sessionId, list);
            }
            const known = new Map(get().conversations.map((item) => [item.id, item]));
            const read: Conversation[] = rows.map((row) => {
                const prev = known.get(row.id);
                return {
                  ...row,
                  // A Bot works on the computer its record names, also when its last turn ran on another.
                  ...(prev && isBotThread(prev) ? { device_id: prev.device_id } : {}),
                  engine_id: (row.engine_id || "claude") as EngineId,
                  turns: prev?.turns ?? [],
                  queued: bySession.get(row.id) ?? prev?.queued ?? [],
                  loaded: prev?.loaded ?? false,
                  earlier: prev?.earlier,
                  branch: prev?.branch,
                  added: prev?.added,
                  removed: prev?.removed,
                };
              });
            // One that was just begun here may not have reached the server yet.
            const begun = get().conversations.filter((item) => item.revision === 0 && !rows.some((row) => row.id === item.id));
            set({
              conversations: [...begun, ...read.filter((item) => !item.archived_at)],
              archived: read.filter((item) => item.archived_at),
              loaded: true,
              problem: undefined,
            });
          } catch (reason) {
            set({ problem: reasonOf(reason) });
          }
        },

        load: async (id) => {
          const conversation = find(id);
          if (!conversation) return;
          change(id, () => ({ problem: undefined }));
          try {
            const [page, queued] = await Promise.all([
              listTurns(server, id).catch((reason) => {
                // The server learns about a Bot's conversation when the Bot starts its first job.
                const begun = conversation.revision === 0 && !conversation.turns.length;
                if (begun && reason instanceof ServerError && reason.status === 404) return { turns: [], hasMore: false };
                throw reason;
              }),
              listQueuedMessages(server, { session: id }).catch(() => conversation.queued),
            ]);
            const first = page.turns[0]?.run.id;
            change(id, ({ turns, earlier }) => {
              // Turns that were read before this page stay, as long as nothing is missing in between.
              const at = turns.findIndex((turn) => turn.run.id === first);
              return {
              turns: at > 0 ? [...turns.slice(0, at), ...page.turns] : page.turns,
              earlier: at > 0 ? earlier : page.hasMore,
              queued,
              status: page.turns.at(-1)?.status ?? conversation.status,
              loaded: true,
              problem: undefined,
              };
            });
          } catch (reason) {
            change(id, () => ({ problem: reasonOf(reason), loaded: conversation.turns.length > 0 }));
          }
        },

        loadOlder: async (id) => {
          const first = find(id)?.turns[0]?.run.id;
          if (!first) return;
          const page = await listTurns(server, id, first);
          change(id, ({ turns }) => (turns[0]?.run.id === first ? { turns: [...page.turns, ...turns], earlier: page.hasMore } : {}));
        },

        answer: async (id, _runId, requestId, answer) => {
          const computer = computerOf(id);
          if (!computer?.online) {
            throw new Error(`${computer?.name ?? "Its computer"} is asleep or offline. Nothing was sent.`);
          }
          await hostRemoteTurnAnswer(computer.id, {
            session: id,
            request_id: requestId,
            answer,
          });
          await get().load(id);
        },

        steer: async (id, text) => {
          const conversation = find(id);
          const computer = computerOf(id);
          if (!conversation || !computer?.online) {
            throw new Error(`${computer?.name ?? "Its computer"} is asleep or offline. Nothing was sent.`);
          }
          const live = liveTurn(conversation.turns);
          if (!live) {
            await get().send(id, { text });
            return;
          }
          await hostSteerTurn(computer.id, {
            run_id: live.run.id,
            text,
            client_message_id: newId(),
          });
          await get().load(id);
        },

        send: async (id, { deviceId, interrupt, text, attachments, model, effort, approval_policy }) => {
          const conversation = find(id);
          if (!conversation) throw new Error("This conversation is no longer available.");
          const botId = parseBotWorkspaceId(conversation.workspace_id);
          const files = attachments?.length ? { attachments } : {};
          if (botId) {
            if (!conversation.device_id) throw new Error("This Bot has no computer. Choose one in its settings.");
            await deliver(
              id,
              {
                computerId: conversation.device_id,
                op: "bot.message",
                args: { session: id, bot_id: botId, text, ...files, ...(interrupt ? { interrupt_now: true } : {}) },
              },
              conversation.device_id,
            );
          } else {
            const targetDeviceId = (deviceId ?? conversation.device_id ?? "").trim();
            if (!targetDeviceId) {
              throw new Error("Choose a reachable computer before sending.");
            }
            if (targetDeviceId !== conversation.device_id) {
              change(id, () => ({ device_id: targetDeviceId }));
            }
            const workspace = get().workspaces.find((item) => item.id === conversation.workspace_id);
            const expandedText = expandWorkflowSkillPrompt(text, {
              spaceId: workspace?.spaceId,
              branch: conversation.branch,
            });
            await deliver(
              id,
              {
                computerId: targetDeviceId,
                op: "conversation.message",
                args: {
                  session: id,
                  text: expandedText,
                  ...(model ? { model } : {}),
                  ...(effort ? { effort } : {}),
                  ...(approval_policy ? { approval_policy } : {}),
                  ...files,
                },
              },
              conversation.device_id,
            );
          }
        },

        sendKept: async (id) => {
          const waiting = () => useUnsent.getState().items.filter((item) => (!item.problem || item.removed) && (!id || item.conversationId === id));
          if (!waiting().length) return;
          // What the server says about these chats now decides whether they still go there.
          await get().loadList();
          if (get().problem) return tryLater();
          await Promise.all([...new Set(waiting().map((item) => item.conversationId))].map(flush));
        },

        unsend: async (id, messageId) => {
          await cancelQueuedMessage(server, messageId);
          change(id, ({ queued }) => ({ queued: queued.filter((item) => item.id !== messageId) }));
        },

        moveWaitingToDevice: async (id, messageId, targetDeviceId) => {
          const conversation = find(id);
          const message = conversation?.queued.find((item) => item.id === messageId);
          if (!conversation || !message) throw new Error("That queued message is no longer waiting.");
          const trimmedTarget = targetDeviceId.trim();
          if (!trimmedTarget) throw new Error("Choose a reachable computer.");

          // Withdraw the waiting entry on the old device first, then re-sign a fresh proof for the chosen device.
          await server(`/me/queued-messages/${encodeURIComponent(messageId)}/withdraw`, {
            method: "POST",
            body: JSON.stringify({}),
          });
          const args = { session: id, text: message.text, attachments: message.attachments };
          const sendTo = (computerId: string) => deliver(id, { computerId, op: "conversation.message", args }, conversation.device_id);
          try {
            await sendTo(trimmedTarget);
          } catch (reason) {
            // It must not be lost, so it waits where it waited before.
            await sendTo(conversation.device_id).catch(() => undefined);
            await refreshQueued(id).catch(() => undefined);
            throw reason;
          }
          change(id, () => ({ device_id: trimmedTarget }));
          await refreshQueued(id);
        },

        steerWaiting: async (id, messageId) => {
          const message = find(id)?.queued.find((item) => item.id === messageId);
          if (!message) return;
          await get().steer(id, message.text);
          await get().unsend(id, messageId);
        },

        reorder: async (id, messageIds) => {
          await reorderQueuedMessages(server, id, messageIds);
          change(id, ({ queued }) => ({
            queued: [...queued].sort((a, b) => messageIds.indexOf(a.id) - messageIds.indexOf(b.id)),
          }));
        },

        stop: async (id, force) => {
          const conversation = find(id);
          const computer = computerOf(id);
          if (!conversation || !computer?.online) {
            throw new Error(`${computer?.name ?? "Its computer"} is asleep or offline. Can't confirm Stop until it wakes up.`);
          }
          const live = liveTurn(conversation.turns);
          await hostStopTurn(computer.id, {
            session: id,
            ...(live ? { run_id: live.run.id } : {}),
            ...(force ? { force } : {}),
          });
          await get().load(id);
        },

        ran: (id, prompt) => {
          const turn = newTurn(id, prompt);
          change(id, ({ turns }) => ({
            turns: [...turns, turn],
            status: "running",
            updated_at: new Date().toISOString(),
          }));
        },

        start: ({ message, workspaceId, engine, threadId, id = newId(), title: givenTitle }) => {
          const workspace = get().workspaces.find((item) => item.id === workspaceId);
          const deviceId = message.deviceId || workspace?.computerId || "";
          const title = givenTitle ?? message.text.split("\n", 1)[0] ?? message.text;
          const conversation = { ...blankConversation(id, workspaceId, deviceId, engine, title), ...(threadId ? { thread_id: threadId } : {}) };
          set((state) => ({ conversations: [conversation, ...state.conversations] }));
          const { text, attachments, model, effort, approval_policy } = message;
          const expandedText = expandWorkflowSkillPrompt(text, { spaceId: workspace?.spaceId });
          // Both the conversation and its first message are kept here until the server has them.
          keepUnsent({
            conversationId: id,
            from: deviceId,
            begin: {
              workspace_id: workspaceId,
              ...(threadId ? { thread_id: threadId } : {}),
              device_id: deviceId,
              engine_id: engine,
              title,
              status: "idle",
            },
            message: {
              computerId: deviceId,
              op: "conversation.message",
              args: {
                session: id,
                text: expandedText,
                ...(model ? { model } : {}),
                ...(effort ? { effort } : {}),
                ...(approval_policy ? { approval_policy } : {}),
                ...(attachments?.length ? { attachments } : {}),
              },
            },
          });
          void flush(id);
          return id;
        },

        rename: async (id, title) => {
          if (!(await changeConversation(server, id, { title }))) throw new Error("This conversation was deleted on another device.");
          change(id, () => ({ title }));
        },

        archive: async (id) => {
          const row = await changeConversation(server, id, { archived: true });
          set((state) => ({
            conversations: state.conversations.filter((item) => item.id !== id),
            archived: [...state.archived, ...state.conversations.filter((item) => row && item.id === id).map((item) => ({ ...item, ...row, engine_id: item.engine_id }))],
          }));
        },

        restore: async (id) => {
          if (!(await changeConversation(server, id, { archived: false }))) throw new Error("This conversation was deleted on another device.");
          await get().loadList();
        },

        remove: async (id) => {
          await deleteConversation(server, id);
          const others = (list: Conversation[]) => list.filter((item) => item.id !== id);
          set((state) => ({ conversations: others(state.conversations), archived: others(state.archived) }));
        },

        removeComputer: (computerId) =>
          set((state) => ({
            computers: state.computers.filter((item) => item.id !== computerId),
            workspaces: state.workspaces.filter((item) => item.computerId !== computerId),
            conversations: state.conversations.filter((item) => item.device_id !== computerId),
          })),
      };
    },
    {
      name: "work",
      storage: keptOnPhone(),
      partialize: ({ computers, workspaces, conversations }) => ({
        computers,
        workspaces,
        conversations,
      }),
    },
  ),
);

/** The mode as a message names it. */
export const policyOf = (mode: string) => mode.replaceAll("-", "_") as ApprovalPolicyMode;

/** A conversation with a Bot is one that no workspace holds. */
export const isBotThread = (conversation: Conversation) => Boolean(parseBotWorkspaceId(conversation.workspace_id));

/** The workspace a conversation runs in and the computer that holds it. */
export function usePlace(conversation: Conversation) {
  const workspace = useStore((state) => state.workspaces.find((item) => item.id === conversation.workspace_id));
  const computer = useStore((state) => state.computers.find((item) => item.id === conversation.device_id));
  return { workspace, computer };
}
