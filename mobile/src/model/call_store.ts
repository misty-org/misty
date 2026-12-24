import type { CallAudio, SavedSetting } from "@misty/work/calls/call_home";
import { provideCalls } from "@misty/work/calls/call_home";
import type { CallControls } from "@misty/work/calls/call_types";
import { readVoiceFull, resumeVoice } from "@misty/work/calls/voice_channels";
import { createVoicePresence } from "@misty/work/calls/voice_presence";
import { memberCan } from "@misty/work/spaces/space_rights";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { phoneSettings } from "@/shell/this_phone";
import { playCallSound } from "@/calls/call_sounds";
import { useAccount } from "./account_store";
import { keptOnPhone } from "./kept";
import { onLiveMessage, onLiveOpen, sendLive } from "./live";
import { server } from "./server";
import { useSpaces } from "./space_store";

type Setting<T> = { value: T; set: (next: T | ((current: T) => T)) => void };

/** Something about calls this phone keeps. */
const saved = <T>(name: string, value: T): SavedSetting<T> =>
  create<Setting<T>>()(
    persist(
      (set) => ({
        value,
        set: (next) =>
          set((state) => ({
            value: typeof next === "function" ? (next as (current: T) => T)(state.value) : next,
          })),
      }),
      { name, storage: keptOnPhone("phone"), partialize: (state) => ({ value: state.value }) },
    ),
  );

const presence = createVoicePresence(sendLive);
export const { useVoicePresence, watchVoicePresence, clearVoicePresence, resetVoicePresence } = presence;

function handleVoiceMessage(message: Record<string, unknown>) {
  if (message.type === "voice.full") {
    readVoiceFull(message);
  } else if (message.type === "voice") {
    presence.read(message);
  }
}

onLiveMessage(handleVoiceMessage);
onLiveOpen(() => {
  presence.resume();
  resumeVoice();
});
useAccount.subscribe((state, previous) => {
  if (previous.account && !state.account) {
    resetVoicePresence();
  }
});

const nobody: string[] = [];
/** Who is in a voice channel, by ID. */
export const useInVoice = (spaceId: string | undefined, channelId: string | undefined) =>
  useVoicePresence((state) => (spaceId && channelId ? state.bySpace[spaceId]?.[channelId] : undefined) ?? nobody);

export type CallNews = { key: number; message: string; tone?: "error" };

type PhoneCall = {
  /** What the call shows and takes, once it is there. */
  controls: CallControls | null;
  /** Whoever the person put in front, and whose screen they chose among several. */
  pinned: string | null;
  sharerId: string | null;
  /** The last thing that happened to the call. It goes away by itself. */
  news?: CallNews;
};

/** The call this phone is in. */
export const usePhoneCall = create<PhoneCall>(() => ({ controls: null, pinned: null, sharerId: null }));

let told = 0;
export const tellCall = (news: Omit<CallNews, "key">) => {
  const key = ++told;
  usePhoneCall.setState({ news: { ...news, key } });
  setTimeout(() => usePhoneCall.setState((state) => (state.news?.key === key ? { news: undefined } : {})), 6000);
};

const audio = saved<CallAudio>("call-audio", { muted: false, deafened: false });
export const useNoiseReduction = saved("call-noise", true);

provideCalls({
  request: (path, init) => server(path, init),
  send: sendLive,
  presence: useVoicePresence,
  notify: tellCall,
  play: playCallSound,
  moderates: (spaceId, userId) => {
    const record = useSpaces.getState().records?.[spaceId];
    const member = record?.members.find((item) => item.user_id === userId);
    return Boolean(record && member && memberCan(member, record.roles, "members.remove"));
  },
  prepareModerators: (spaceId) => {
    if (!useSpaces.getState().records?.[spaceId]) void useSpaces.getState().load();
  },
  audio,
  noiseReduction: useNoiseReduction,
  // A phone picks the microphone with the speaker, and the camera is the front or the back one.
  device: {
    audioinput: saved("call-microphone", ""),
    audiooutput: saved("call-speaker", ""),
    videoinput: saved("call-camera", ""),
  },
  canPickSpeaker: () => false,
  microphoneHint: () => `Turn it on in ${phoneSettings}.`,
  // The phone filters a call's sound itself, so there is no filter of Misty's to run.
  microphone: (noiseReduction) => ({
    noiseSuppression: noiseReduction,
    echoCancellation: true,
    autoGainControl: true,
  }),
});
