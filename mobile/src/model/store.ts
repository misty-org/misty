import { create } from "zustand";
import * as sample from "./sample";
import type { Answer, Bot, Computer, Conversation, Engine, TurnItem, Workspace } from "./types";

type Store = {
  computers: Computer[];
  workspaces: Workspace[];
  bots: Bot[];
  conversations: Conversation[];
  answer: (id: string, approvalId: string, answer: Answer) => void;
  send: (id: string, text: string) => void;
  stop: (id: string) => void;
  start: (input: { prompt: string; workspaceId: string; engine: Engine }) => string;
  archive: (id: string) => void;
};

let made = 0;
const newId = () => `local-${++made}`;
const settled = (items: TurnItem[]) => items.filter((item) => item.type !== "working");

/** Everything the screens read. It holds sample data until the real client replaces it. */
export const useStore = create<Store>((set, get) => {
  const change = (id: string, edit: (conversation: Conversation) => Partial<Conversation>) =>
    set((state) => ({
      conversations: state.conversations.map((item) =>
        item.id === id ? { ...item, ...edit(item) } : item,
      ),
    }));
  return {
    computers: sample.computers,
    workspaces: sample.workspaces,
    bots: sample.bots,
    conversations: sample.conversations,
    answer: (id, approvalId, answer) =>
      change(id, ({ items }) => {
        const answered = items.map((item): TurnItem =>
          item.type === "approval" && item.approval.id === approvalId
            ? { ...item, approval: { ...item.approval, answer } }
            : item,
        );
        return answer === "denied"
          ? { items: answered, state: "idle", preview: "You denied a request" }
          : {
              items: [...answered, { id: newId(), type: "working", text: "Working" }],
              state: "working",
              preview: "Working",
            };
      }),
    send: (id, text) =>
      change(id, ({ items }) => ({
        items: [
          ...settled(items),
          { id: newId(), type: "user", text },
          { id: newId(), type: "working", text: "Working" },
        ],
        state: "working",
        preview: "Working",
        when: "now",
      })),
    stop: (id) =>
      change(id, ({ items }) => ({ items: settled(items), state: "idle", preview: "Stopped" })),
    start: ({ prompt, workspaceId, engine }) => {
      const id = newId();
      const conversation: Conversation = {
        id,
        title: prompt.slice(0, 60),
        workspaceId,
        engine,
        state: "idle",
        preview: "",
        when: "now",
        items: [],
      };
      set((state) => ({ conversations: [conversation, ...state.conversations] }));
      get().send(id, prompt);
      return id;
    },
    archive: (id) =>
      set((state) => ({ conversations: state.conversations.filter((item) => item.id !== id) })),
  };
});

/** The workspace a conversation runs in and the computer that holds it. */
export function usePlace(workspaceId: string) {
  const workspace = useStore((state) => state.workspaces.find((item) => item.id === workspaceId));
  const computer = useStore((state) =>
    state.computers.find((item) => item.id === workspace?.computerId),
  );
  return { workspace, computer };
}
