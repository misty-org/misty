import { parseBotWorkspaceId } from "@misty/work/bots/bot_identity";
import { changeConversation, deleteConversation, listConversations, listTurns, saveConversation } from "@misty/work/conversation/conversations_api";
import type { EngineId } from "@misty/work/engines/engine_names";
import {
  hostRemoteTurnAnswer,
  hostSteerTurn,
  hostStopTurn,
} from "@misty/work/host/host_requests";
import type { ApprovalPolicyMode, RequestAnswer } from "@misty/work/host/host_types";
import {
  cancelQueuedMessage,
  listQueuedMessages,
  reorderQueuedMessages,
  sendQueuedMessage,
  type MessageRequest,
  type QueuedMessage,
} from "@misty/work/host/queued_messages";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { reasonOf } from "./reason";
import { useDeviceTrust } from "./device_trust_store";
import { keptOnPhone } from "./kept";
import { server, ServerError, signHostProof } from "./server";
import { liveTurn, newId, newTurn } from "./turn_events";
import type { Computer, Conversation, Workspace } from "./types";

/** What the person sends. Settings that are left out stay as they are in the conversation. */
export type Message = Omit<MessageRequest, "session"> & {
  /** Optional explicit computer override (e.g. chosen inline from the reachable-only device picker). */
  deviceId?: string;
  /** Optional Bot execution metadata when sending to a Bot thread. */
  bot?: {
    provider: string;
    instructions?: string;
    location?: string | null;
  };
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
  /** Starts the next turn or queues it for the explicitly chosen computer. */
  send: (id: string, message: Message) => Promise<void>;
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
  /** `threadId` is the thread of the workspace it belongs to. */
  start: (input: { message: Message; workspaceId: string; engine: EngineId; threadId?: string }) => string;
  rename: (id: string, title: string) => Promise<void>;
  /** Takes a conversation off the list, on every device. */
  archive: (id: string) => Promise<void>;
  restore: (id: string) => Promise<void>;
  remove: (id: string) => Promise<void>;
  /** Drops a computer that was revoked, with what only it could show. */
  removeComputer: (computerId: string) => void;
};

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

        send: async (id, { deviceId, bot, text, attachments, model, effort, approval_policy }) => {
          const conversation = find(id);
          if (!conversation) throw new Error("This conversation is no longer available.");
          const targetDeviceId = (deviceId ?? conversation.device_id ?? "").trim();
          if (!targetDeviceId) {
            throw new Error("Choose a reachable computer before sending.");
          }
          const isBot = Boolean(parseBotWorkspaceId(conversation.workspace_id));
          if (targetDeviceId !== conversation.device_id) {
            change(id, () => ({ device_id: targetDeviceId }));
          }
          const baseArgs: MessageRequest = {
            session: id,
            text,
            ...(model ? { model } : {}),
            ...(effort ? { effort } : {}),
            ...(approval_policy ? { approval_policy } : {}),
            ...(attachments && attachments.length > 0 ? { attachments } : {}),
          };
          if (isBot) {
            await sendQueuedMessage(server, signHostProof, {
              computerId: targetDeviceId,
              op: "bot.message",
              args: {
                ...baseArgs,
                provider: bot?.provider || conversation.engine_id || "claude",
                ...(bot?.instructions ? { instructions: bot.instructions } : {}),
                ...(bot?.location ? { location: bot.location } : {}),
              },
            });
          } else {
            await sendQueuedMessage(server, signHostProof, {
              computerId: targetDeviceId,
              op: "conversation.message",
              args: baseArgs,
            });
          }
          await refreshQueued(id).catch(() => undefined);
          void get().load(id);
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
          const sendTo = (computerId: string) =>
            message.op === "bot.message"
              ? sendQueuedMessage(server, signHostProof, { computerId, op: "bot.message", args: { ...args, provider: conversation.engine_id || "claude" } })
              : sendQueuedMessage(server, signHostProof, { computerId, op: "conversation.message", args });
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

        start: ({ message, workspaceId, engine, threadId }) => {
          const workspace = get().workspaces.find((item) => item.id === workspaceId);
          const deviceId = message.deviceId || workspace?.computerId || "";
          const id = newId();
          const title = message.text.split("\n", 1)[0] ?? message.text;
          const conversation = { ...blankConversation(id, workspaceId, deviceId, engine, title), ...(threadId ? { thread_id: threadId } : {}) };
          set((state) => ({ conversations: [conversation, ...state.conversations] }));
          void saveConversation(
            server,
            id,
            {
              workspace_id: workspaceId,
              ...(threadId ? { thread_id: threadId } : {}),
              device_id: deviceId,
              engine_id: engine,
              title,
              status: "idle",
            },
            0,
          )
            .then(() => get().send(id, message))
            .catch((reason) => change(id, () => ({ problem: reasonOf(reason) })));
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

/** A Bot's thread is a conversation that no workspace holds. */
export const isBotThread = (conversation: Conversation) => Boolean(parseBotWorkspaceId(conversation.workspace_id));

/** The workspace a conversation runs in and the computer that holds it. */
export function usePlace(conversation: Conversation) {
  const workspace = useStore((state) => state.workspaces.find((item) => item.id === conversation.workspace_id));
  const computer = useStore((state) => state.computers.find((item) => item.id === conversation.device_id));
  return { workspace, computer };
}
