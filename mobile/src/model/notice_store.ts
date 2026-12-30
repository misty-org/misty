import {
  DEFAULT_PHONE_SEVERITIES,
  agentNoticesFromSeverities,
  deleteHostNotificationPreferences,
  fetchNotificationPreferences,
  normalizeSeverityMap,
  resolveHostSeverities,
  saveNoticeFilter,
  saveNotificationPreferences,
  severitiesFromAgentNotices,
  type AgentNotices,
  type DueReminder,
  withNoticeKind,
  type NoticeKind,
  type PhoneNoticeFilter,
  type SeverityToggleMap,
  type TaskNotices,
} from "@misty/work/notices/phone_notices";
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
  severities: SeverityToggleMap;
  hostSeverities: Record<string, SeverityToggleMap>;
  tasks: TaskNotices;
  due: DueReminder;
  /** Whole Spaces. A chat knows itself whether it is muted. */
  mutedSpaces: string[];
  /** Why the server doesn't know the latest of these. */
  problem?: string;
  choose: (next: Partial<Pick<NoticeState, "spaces" | "agents" | "tasks" | "due">>) => void;
  setKind: (kind: NoticeKind, on: boolean, hostDeviceId?: string) => void;
  clearHostOverride: (hostDeviceId: string) => void;
  loadPreferences: () => Promise<void>;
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
      severities: { ...DEFAULT_PHONE_SEVERITIES },
      hostSeverities: {},
      tasks: "all",
      due: "day_before",
      mutedSpaces: [],
      choose: (next) => {
        if (next.agents !== undefined) {
          const severities = severitiesFromAgentNotices(next.agents, get().severities);
          set({ ...next, severities });
          void saveNotificationPreferences(server, "", severities).catch(() => undefined);
        } else {
          set(next);
        }
        void get().save();
      },
      setKind: (kind, on, hostDeviceId) => {
        const current = get();
        if (hostDeviceId) {
          const base = resolveHostSeverities(
            { default: current.severities, hosts: current.hostSeverities },
            hostDeviceId,
          );
          const nextHost = withNoticeKind(base, kind, on);
          set({ hostSeverities: { ...current.hostSeverities, [hostDeviceId]: nextHost } });
          void saveNotificationPreferences(server, hostDeviceId, nextHost)
            .then(() => set({ problem: undefined }))
            .catch((reason) => set({ problem: reasonOf(reason) }));
          return;
        }
        const nextSeverities = withNoticeKind(current.severities, kind, on);
        const agents = agentNoticesFromSeverities(nextSeverities);
        set({ severities: nextSeverities, agents });
        void Promise.all([
          saveNotificationPreferences(server, "", nextSeverities),
          get().save(),
        ])
          .then(() => set({ problem: undefined }))
          .catch((reason) => set({ problem: reasonOf(reason) }));
      },
      clearHostOverride: (hostDeviceId) => {
        const nextHosts = { ...get().hostSeverities };
        delete nextHosts[hostDeviceId];
        set({ hostSeverities: nextHosts });
        void deleteHostNotificationPreferences(server, hostDeviceId)
          .then(() => set({ problem: undefined }))
          .catch((reason) => set({ problem: reasonOf(reason) }));
      },
      loadPreferences: async () => {
        try {
          const remote = await fetchNotificationPreferences(server, DEFAULT_PHONE_SEVERITIES);
          set({
            severities: remote.default,
            hostSeverities: remote.hosts,
            agents: agentNoticesFromSeverities(remote.default),
          });
        } catch {
          // Offline or older server: keep locally persisted preferences.
        }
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
    {
      name: "notices",
      storage: keptOnPhone(),
      partialize: ({ spaces, agents, severities, hostSeverities, tasks, due, mutedSpaces }) => ({
        spaces,
        agents,
        severities,
        hostSeverities,
        tasks,
        due,
        mutedSpaces,
      }),
      merge: (persisted, current) => {
        const raw = (persisted && typeof persisted === "object" ? persisted : {}) as Partial<NoticeState>;
        const severities = raw.severities
          ? normalizeSeverityMap(raw.severities, DEFAULT_PHONE_SEVERITIES)
          : raw.agents
            ? severitiesFromAgentNotices(raw.agents, DEFAULT_PHONE_SEVERITIES)
            : { ...DEFAULT_PHONE_SEVERITIES };
        const hostSeverities: Record<string, SeverityToggleMap> = {};
        if (raw.hostSeverities && typeof raw.hostSeverities === "object") {
          for (const [hostId, map] of Object.entries(raw.hostSeverities)) {
            if (hostId) hostSeverities[hostId] = normalizeSeverityMap(map, severities);
          }
        }
        return {
          ...current,
          ...raw,
          severities,
          hostSeverities,
          agents: agentNoticesFromSeverities(severities),
        };
      },
    },
  ),
);

/** Tells the server whenever a chat is muted or unmuted or the phone is not to be disturbed, and once as Misty opens. */
export function keepNoticesSaved() {
  const mutedNow = () => filterOf(useNotices.getState()).muted.join();
  let told = mutedNow();
  void useNotices.getState().loadPreferences();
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
