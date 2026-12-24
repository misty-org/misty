import { saveNoticeFilter, type AgentNotices, type DueReminder, type PhoneNoticeFilter, type TaskNotices } from "@misty/work/notices/phone_notices";
import { chatMuteId, withMuted, type SpaceNotices } from "@misty/work/spaces/message_notices";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { useAccount } from "./account_store";
import { reasonOf } from "./reason";
import { conversationOf, useChats } from "./chat_store";
import { useDoNotDisturb } from "./do_not_disturb";
import { keptOnPhone } from "./kept";
import { server } from "./server";

type NoticeState = {
  spaces: SpaceNotices;
  agents: AgentNotices;
  tasks: TaskNotices;
  due: DueReminder;
  /** Whole Spaces. A chat knows itself whether it is muted. */
  mutedSpaces: string[];
  /** Why the server doesn't know the latest of these. */
  problem?: string;
  choose: (next: Partial<Pick<NoticeState, "spaces" | "agents" | "tasks" | "due">>) => void;
  muteSpace: (id: string, on: boolean) => void;
  save: () => Promise<void>;
};

/** What the server is told. "Do not disturb" sends none of the choices, and they come back once it is off. */
const filterOf = ({ spaces, agents, tasks, due, mutedSpaces }: NoticeState): PhoneNoticeFilter => ({
  ...(useDoNotDisturb.getState().on ? ({ spaces: "off", agents: "off", tasks: "off", due: "off" } as const) : { spaces, agents, tasks, due }),
  timezone: Intl.DateTimeFormat().resolvedOptions().timeZone,
  muted: [...mutedSpaces, ...useChats.getState().chats.flatMap((chat) => (chat.muted ? chatMuteId(chat.spaceId, conversationOf(chat)) : []))],
});

/** What may reach this phone's lock screen. The server holds back the rest. */
export const useNotices = create<NoticeState>()(
  persist(
    (set, get) => ({
      spaces: "mentions",
      agents: "all",
      tasks: "all",
      due: "day_before",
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
    { name: "notices", storage: keptOnPhone(), partialize: ({ spaces, agents, tasks, due, mutedSpaces }) => ({ spaces, agents, tasks, due, mutedSpaces }) },
  ),
);

/** Tells the server whenever a chat is muted or unmuted or the phone is not to be disturbed, and once as Misty opens. */
export function keepNoticesSaved() {
  const mutedNow = () => filterOf(useNotices.getState()).muted.join();
  let told = mutedNow();
  void useNotices.getState().save();
  const stops = [
    useChats.subscribe(() => {
      const next = mutedNow();
      if (next === told) return;
      told = next;
      void useNotices.getState().save();
    }),
    useDoNotDisturb.subscribe(() => void useNotices.getState().save()),
    // The status of that name quiets this phone too, wherever it was chosen.
    useAccount.subscribe(({ status }, before) => {
      if (status.showing !== before.status.showing) useDoNotDisturb.setState({ on: status.showing === "dnd" });
    }),
  ];
  return () => stops.forEach((stop) => stop());
}
