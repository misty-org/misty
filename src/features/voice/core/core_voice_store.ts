import { create } from "zustand";
import { onRealtimeMessage, sendRealtimeMessage } from "@/api/realtime/realtime_extras";
import type { HubTaskReport } from "@/features/spaces";

export type CoreVoiceState = "deafened" | "listening" | "thinking" | "speaking";

export interface CoreVoiceChannelStatus {
  state: CoreVoiceState;
  holderUserId: string | null;
  queuedUserIds: string[];
  joined?: boolean;
}

export interface CoreVoiceBusyNotice {
  spaceId: string;
  channelId: string;
  holderUserId: string;
  queued: boolean;
}

export interface QueuedSpokenReport {
  spaceId: string;
  content: string;
  report: HubTaskReport;
}

interface CoreVoiceStoreState {
  byChannel: Record<string, CoreVoiceChannelStatus>;
  busyNotice: CoreVoiceBusyNotice | null;
  mutedForMe: boolean;
  pendingReports: QueuedSpokenReport[];
  setChannelStatus: (channelId: string, status: CoreVoiceChannelStatus) => void;
  setBusyNotice: (notice: CoreVoiceBusyNotice | null) => void;
  setMutedForMe: (muted: boolean) => void;
  enqueueReport: (item: QueuedSpokenReport) => void;
  shiftReport: () => QueuedSpokenReport | undefined;
  clearReports: () => void;
}

const defaultStatus: CoreVoiceChannelStatus = {
  state: "deafened",
  holderUserId: null,
  queuedUserIds: [],
};

export const useCoreVoiceStore = create<CoreVoiceStoreState>((set, get) => ({
  byChannel: {},
  busyNotice: null,
  mutedForMe: false,
  pendingReports: [],
  setChannelStatus(channelId, status) {
    set((state) => ({ byChannel: { ...state.byChannel, [channelId]: status } }));
  },
  setBusyNotice(busyNotice) {
    set({ busyNotice });
  },
  setMutedForMe(mutedForMe) {
    set({ mutedForMe });
  },
  enqueueReport(item) {
    set((state) => {
      if (state.pendingReports.some((r) => r.report.taskId === item.report.taskId)) return state;
      return { pendingReports: [...state.pendingReports, item] };
    });
  },
  shiftReport() {
    const first = get().pendingReports[0];
    if (!first) return undefined;
    set((state) => ({ pendingReports: state.pendingReports.slice(1) }));
    return first;
  },
  clearReports() {
    set({ pendingReports: [] });
  },
}));

export function coreVoiceStatusOf(channelId: string): CoreVoiceChannelStatus {
  return useCoreVoiceStore.getState().byChannel[channelId] ?? defaultStatus;
}

export function acquireCoreVoiceTurn(spaceId: string, channelId: string) {
  sendRealtimeMessage({ type: "core.voice.acquire", space_id: spaceId, channel_id: channelId });
}

export function setCoreVoiceTurnState(
  spaceId: string,
  channelId: string,
  state: CoreVoiceState,
) {
  sendRealtimeMessage({
    type: "core.voice.state",
    space_id: spaceId,
    channel_id: channelId,
    state,
  });
}

export function releaseCoreVoiceTurn(spaceId: string, channelId: string) {
  sendRealtimeMessage({ type: "core.voice.release", space_id: spaceId, channel_id: channelId });
}

export function setCoreVoiceJoined(spaceId: string, channelId: string, joined: boolean) {
  sendRealtimeMessage({
    type: joined ? "core.voice.join" : "core.voice.leave",
    space_id: spaceId,
    channel_id: channelId,
  });
}

export function syncCoreVoiceTurn(spaceId: string, channelId: string) {
  sendRealtimeMessage({ type: "core.voice.sync", space_id: spaceId, channel_id: channelId });
}

let installed = false;

export function installCoreVoiceRealtime() {
  if (installed) return;
  installed = true;
  onRealtimeMessage("core.voice.state", (msg) => {
    const channelId = typeof msg.channel_id === "string" ? msg.channel_id : "";
    if (!channelId) return;
    const rawState = typeof msg.state === "string" ? msg.state : "deafened";
    const state: CoreVoiceState =
      rawState === "listening" || rawState === "thinking" || rawState === "speaking"
        ? rawState
        : "deafened";
    const holderUserId = typeof msg.holder_user_id === "string" ? msg.holder_user_id : null;
    const queuedUserIds = Array.isArray(msg.queued_user_ids)
      ? msg.queued_user_ids.filter((id): id is string => typeof id === "string")
      : [];
    useCoreVoiceStore.getState().setChannelStatus(channelId, {
      state,
      holderUserId,
      queuedUserIds,
      joined: msg.joined === true,
    });
    const busy = useCoreVoiceStore.getState().busyNotice;
    if (busy && busy.channelId === channelId && state === "deafened") {
      useCoreVoiceStore.getState().setBusyNotice(null);
    }
  });

  onRealtimeMessage("core.voice.busy", (msg) => {
    const spaceId = typeof msg.space_id === "string" ? msg.space_id : "";
    const channelId = typeof msg.channel_id === "string" ? msg.channel_id : "";
    const holderUserId = typeof msg.holder_user_id === "string" ? msg.holder_user_id : "";
    if (!channelId || !holderUserId) return;
    useCoreVoiceStore.getState().setBusyNotice({
      spaceId,
      channelId,
      holderUserId,
      queued: msg.queued === true,
    });
  });
}
