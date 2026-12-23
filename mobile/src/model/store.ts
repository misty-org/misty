import { parseBotWorkspaceId } from "@misty/work/bots/bot_identity";
import type { ConversationTurn } from "@misty/work/conversation/saved_turns";
import type { ApprovalPolicyMode, RequestAnswer } from "@misty/work/host/host_types";
import type { MessageRequest } from "@misty/work/host/queued_messages";
import type { EngineId } from "@misty/work/engines/engine_names";
import type { EngineAnswers } from "@misty/work/turns/question_answers";
import type { Item } from "@misty/work/turns/turn_item_types";
import { create } from "zustand";
import "./sample_computer";
import * as sample from "./sample";
import { itemEvent, liveTurn, newId, newTurn, withEvents, withItem } from "./turn_events";
import type { Computer, Conversation, Workspace } from "./types";

/** What the person sends. Settings that are left out stay as they are in the conversation. */
export type Message = Omit<MessageRequest, "session">;

type Store = {
  computers: Computer[];
  workspaces: Workspace[];
  conversations: Conversation[];
  /** Reads the conversation's turns from the server. Why it couldn't is left on the conversation. */
  load: (id: string) => Promise<void>;
  /** Answers what an agent waits for. It throws when its computer can't be reached. */
  answer: (id: string, runId: string, requestId: string, answer: RequestAnswer) => Promise<void>;
  /** Tells a running agent something more. */
  steer: (id: string, text: string) => Promise<void>;
  /** Starts the next turn, or leaves the message for its computer when that one is asleep. */
  send: (id: string, message: Message) => Promise<void>;
  /** Takes back a message that still waits. */
  unsend: (id: string, messageId: string) => Promise<void>;
  /** Tells the running agent a waiting message now, instead of when it is done. */
  steerWaiting: (id: string, messageId: string) => Promise<void>;
  /** Puts the messages that wait in another order. */
  reorder: (id: string, messageIds: readonly string[]) => Promise<void>;
  stop: (id: string) => Promise<void>;
  /** A Bot was started on its own, such as by its schedule. */
  ran: (id: string, prompt: string) => void;
  start: (input: { message: Message; workspaceId: string; engine: EngineId }) => string;
  archive: (id: string) => void;
  makeMain: (computerId: string) => void;
  /** Takes a computer off the account, and what it holds off this phone. */
  removeComputer: (computerId: string) => void;
};

const soon = (ms = 250) => new Promise((done) => setTimeout(done, ms));

/** Everything the screens read. It holds sample data until the real client replaces it. */
export const useStore = create<Store>((set, get) => {
  const change = (id: string, edit: (conversation: Conversation) => Partial<Conversation>) =>
    set((state) => ({
      conversations: state.conversations.map((item) => (item.id === id ? { ...item, ...edit(item) } : item)),
    }));
  const changeTurn = (id: string, runId: string, edit: (turn: ConversationTurn) => ConversationTurn) =>
    change(id, ({ turns }) => {
      const next = turns.map((turn) => (turn.run.id === runId ? edit(turn) : turn));
      return { turns: next, status: next.at(-1)?.status ?? "idle", updated_at: new Date().toISOString() };
    });
  const find = (id: string) => get().conversations.find((item) => item.id === id);
  const computerOf = (id: string) => get().computers.find((item) => item.id === find(id)?.device_id);
  /** Everything an agent is told goes to its computer, which has to be awake. */
  const reach = async (id: string) => {
    await soon();
    const computer = computerOf(id);
    if (!computer?.online) throw new Error(`${computer?.name ?? "Its computer"} is asleep or offline. Nothing was sent.`);
  };
  return {
    computers: sample.computers,
    workspaces: sample.workspaces,
    conversations: sample.conversations,
    load: async (id) => {
      const conversation = find(id);
      if (!conversation || (conversation.loaded && !conversation.problem)) return;
      const again = Boolean(conversation.problem);
      change(id, () => ({ problem: undefined, loaded: false }));
      await soon(again ? 600 : 150);
      change(id, () =>
        id === sample.unreadable && !again
          ? { problem: "Misty couldn’t reach the server. Check your connection." }
          : { loaded: true },
      );
    },
    answer: async (id, runId, requestId, answer) => {
      await reach(id);
      changeTurn(id, runId, (turn) => {
        const asks = (item: Item) =>
          item.type === "input_request"
            ? item.requestId === requestId
            : item.type === "proposed_plan" && item.review.state === "waiting" && item.review.requestId === requestId;
        switch (answer.kind) {
          case "approval": {
            const { decision } = answer.answer;
            const skipped = withItem(turn, asks, (item) => ({ ...item, status: "completed", answers: {} }) as typeof item, "running");
            if (skipped !== turn) return skipped;
            const told = withEvents(turn, [["approval_decision", { approval_id: requestId, decision: decision === "deny_with_note" ? "deny" : decision }]]);
            return decision === "cancel" ? withEvents(told, [["canceled", {}]], "canceled") : { ...told, status: "running" };
          }
          case "input":
            return withItem(turn, asks, (item) => ({ ...item, status: "completed", answers: (answer.answer as EngineAnswers) ?? {} }) as typeof item, "running");
          case "plan": {
            const { plan, ...rest } = answer.answer;
            const review = plan === "approve" ? { state: "approved" } : { state: plan, ...rest };
            return withItem(turn, asks, (item) => ({ ...item, status: "completed", review }) as typeof item, "running");
          }
        }
      });
    },
    steer: async (id, text) => {
      await reach(id);
      const live = liveTurn(find(id)?.turns ?? []);
      if (!live) return get().send(id, { text });
      changeTurn(id, live.run.id, (turn) => withEvents(turn, [itemEvent({ type: "user_message", text, attachments: [], intent: "steer" })]));
    },
    send: async (id, { text, attachments = [] }) => {
      await soon(100);
      const conversation = find(id);
      if (!conversation) return;
      if (!computerOf(id)?.online || liveTurn(conversation.turns)) {
        change(id, ({ queued }) => ({ queued: [...queued, sample.waits(conversation, text, attachments)] }));
        return;
      }
      const turn = newTurn(id, text, Date.now(), attachments.map(({ name, mime }) => ({ name, mime, size: 0 })));
      change(id, ({ turns }) => ({ turns: [...turns, turn], status: "running", updated_at: new Date().toISOString() }));
    },
    unsend: async (id, messageId) => {
      await soon(100);
      change(id, ({ queued }) => ({ queued: queued.filter((item) => item.id !== messageId) }));
    },
    steerWaiting: async (id, messageId) => {
      const message = find(id)?.queued.find((item) => item.id === messageId);
      if (!message) return;
      await get().steer(id, message.text);
      await get().unsend(id, messageId);
    },
    reorder: async (id, messageIds) => {
      await soon(100);
      change(id, ({ queued }) => ({ queued: [...queued].sort((a, b) => messageIds.indexOf(a.id) - messageIds.indexOf(b.id)) }));
    },
    stop: async (id) => {
      await reach(id);
      const live = liveTurn(find(id)?.turns ?? []);
      if (!live) return;
      changeTurn(id, live.run.id, (turn) => withEvents(turn, [["canceled", {}]], "canceled"));
      const [next] = find(id)?.queued ?? [];
      if (!next) return;
      await get().unsend(id, next.id);
      await get().send(id, next);
    },
    ran: (id, prompt) => {
      const turn = newTurn(id, prompt);
      change(id, ({ turns }) => ({ turns: [...turns, turn], status: "running", updated_at: new Date().toISOString() }));
    },
    start: ({ message, workspaceId, engine }) => {
      const workspace = get().workspaces.find((item) => item.id === workspaceId);
      const conversation: Conversation = {
        ...sample.blank(newId(), workspaceId, workspace?.computerId ?? "", engine),
        title: message.text.split("\n", 1)[0] ?? message.text,
      };
      set((state) => ({ conversations: [conversation, ...state.conversations] }));
      void get().send(conversation.id, message);
      return conversation.id;
    },
    archive: (id) =>
      set((state) => ({ conversations: state.conversations.filter((item) => item.id !== id) })),
    makeMain: (computerId) =>
      set((state) => ({ computers: state.computers.map((item) => ({ ...item, main: item.id === computerId })) })),
    removeComputer: (computerId) =>
      set((state) => {
        return {
          computers: state.computers.filter((item) => item.id !== computerId),
          workspaces: state.workspaces.filter((item) => item.computerId !== computerId),
          conversations: state.conversations.filter((item) => item.device_id !== computerId),
        };
      }),
  };
});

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
