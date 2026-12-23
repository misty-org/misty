import { saveNoticeFilter, type AgentNotices, type PhoneNoticeFilter } from "@misty/work/notices/phone_notices";
import { chatMuteId, withMuted, type SpaceNotices } from "@misty/work/spaces/message_notices";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { reasonOf } from "./asked";
import { useChats } from "./chat_store";
import { defaultChatId, type Chat } from "./chat_types";
import { keptOnPhone } from "./kept";
import { server } from "./server";

type NoticeState = {
  spaces: SpaceNotices;
  agents: AgentNotices;
  /** Whole Spaces. A chat knows itself whether it is muted. */
  mutedSpaces: string[];
  /** Why the server doesn't know the latest of these. */
  problem?: string;
  choose: (next: Partial<Pick<NoticeState, "spaces" | "agents">>) => void;
  muteSpace: (id: string, on: boolean) => void;
  save: () => Promise<void>;
};

/** The conversation behind a chat, as the server names it. A Space's own chat has none. */
export const conversationOf = (chat: Pick<Chat, "id" | "spaceId">) => (chat.id === defaultChatId(chat.spaceId) ? "" : chat.id);

const filterOf = ({ spaces, agents, mutedSpaces }: NoticeState): PhoneNoticeFilter => ({
  spaces,
  agents,
  muted: [...mutedSpaces, ...useChats.getState().chats.flatMap((chat) => (chat.muted ? chatMuteId(chat.spaceId, conversationOf(chat)) : []))],
});

/** What may reach this phone's lock screen. The server holds back the rest. */
export const useNotices = create<NoticeState>()(
  persist(
    (set, get) => ({
      spaces: "mentions",
      agents: "all",
      mutedSpaces: [],
      choose: (next) => {
        set(next);
        void get().save();
      },
      muteSpace: (id, on) => {
        set({ mutedSpaces: withMuted(get().mutedSpaces, id, on) });
        void get().save();
      },
      save: async () => {
        const filter = filterOf(get());
        const same = () => JSON.stringify(filterOf(get())) === JSON.stringify(filter);
        try {
          await saveNoticeFilter(server, filter);
          if (same()) set({ problem: undefined });
        } catch (reason) {
          if (same()) set({ problem: reasonOf(reason) });
        }
      },
    }),
    { name: "notices", storage: keptOnPhone(), partialize: ({ spaces, agents, mutedSpaces }) => ({ spaces, agents, mutedSpaces }) },
  ),
);

/** Tells the server whenever a chat is muted or unmuted, and once as Misty opens. */
export function keepNoticesSaved() {
  const mutedNow = () => filterOf(useNotices.getState()).muted.join();
  let told = mutedNow();
  void useNotices.getState().save();
  return useChats.subscribe(() => {
    const next = mutedNow();
    if (next === told) return;
    told = next;
    void useNotices.getState().save();
  });
}
