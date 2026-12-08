import { create } from "zustand";
import { callEncryptionSupported } from "./call_support";
import { directAPI, type CallConfig } from "@/features/direct/api";

export type CallPlace = { kind: "voice"; spaceId: string; channelId: string; name: string };

export interface ActiveCall {
  place: CallPlace;
  room: string;
  video: boolean;
  muted?: boolean;
  key: Uint8Array<ArrayBuffer>;
  state: "connecting" | "live";
  caller: boolean;
  answered: boolean;
}

export interface LiveCallAudio {
  micOn: boolean;
  deafened: boolean;
  noiseReduction: boolean;
  toggleMic(): void;
  toggleDeafen(): void;
  setNoiseReduction(on: boolean): void;
  activeDevice(kind: "audioinput" | "audiooutput"): string;
  pickDevice(kind: "audioinput" | "audiooutput", deviceId: string): void;
}

interface CallState {
  config: CallConfig | null;
  active: ActiveCall | null;
  speaking: string[];
  setSpeaking(userIds: string[]): void;
  mic: { on: boolean; set(on: boolean): void } | null;
  audio: LiveCallAudio | null;
  loadConfig(): void;
  join(
    place: CallPlace,
    room: string,
    key: Uint8Array<ArrayBuffer>,
    video?: boolean,
    muted?: boolean,
  ): void;
  setLive(): void;
  setAnswered(): void;
  leave(): void;
}

export const voiceRoom = (spaceId: string, channelId: string) =>
  `space:${spaceId}:voice:${channelId}`;

let configRequested = false;

export const useCallStore = create<CallState>((set, get) => ({
  config: null,
  active: null,
  speaking: [],
  mic: null,
  audio: null,
  setSpeaking(userIds) {
    const current = get().speaking;
    if (current.length === userIds.length && current.every((id, index) => id === userIds[index]))
      return;
    set({ speaking: userIds });
  },
  loadConfig() {
    if (configRequested) return;
    configRequested = true;
    void directAPI
      .callConfig()
      .then((config) => set({ config }))
      .catch(() => {
        configRequested = false;
      });
  },
  join(place, room, key, video = false, muted = false) {
    if (get().active || !callEncryptionSupported()) return;
    set({
      active: {
        place,
        room,
        video,
        muted,
        key,
        state: "connecting",
        caller: false,
        answered: true,
      },
    });
  },
  setLive() {
    const active = get().active;
    if (active) set({ active: { ...active, state: "live" } });
  },
  setAnswered() {
    const active = get().active;
    if (active && !active.answered) set({ active: { ...active, answered: true } });
  },
  leave() {
    if (!get().active) return;
    set({ active: null, speaking: [], mic: null, audio: null });
  },
}));

export function useCallsAvailable(): boolean {
  const enabled = useCallStore((state) => Boolean(state.config?.enabled));
  return enabled && callEncryptionSupported();
}
