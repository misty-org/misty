import type { Room, Track } from "livekit-client";
import type { CallDeviceKind } from "./callHome";
import type { CallReaction } from "./callSignals";

/** A camera or a shared screen. Each app shows it its own way. */
export type CallVideo = Pick<Track, "attach" | "detach">;

export interface CallPerson {
  id: string;
  name: string;
  self: boolean;
  speaking: boolean;
  micOn: boolean;
  camera?: CallVideo;
  screen?: CallVideo;
  sharing: boolean;
  watching: boolean;
  weak: boolean;
  hand: boolean;
  handPlace?: number;
  deafened: boolean;
  reaction?: CallReaction;
  volume: number;
  audio: Track[];
}

export interface ScreenSharePreset {
  resolution?: "720p" | "1080p" | "1440p";
  fps?: 15 | 30 | 60;
  contentHint?: "detail" | "motion";
  audio?: boolean;
}

export interface CallControls {
  room: Room | null;
  people: CallPerson[];
  micOn: boolean;
  cameraOn: boolean;
  screenOn: boolean;
  reconnecting: boolean;
  audioBlocked?: boolean;
  deafened: boolean;
  handUp: boolean;
  noiseReduction: boolean;
  silentMic: boolean;
  systemMic?: boolean;
  offerLowerHand: boolean;
  startAudio?(): void;
  toggleDeafen(): void;
  toggleHand(): void;
  lowerHandOf(personId: string): void;
  moderate(
    personId: string,
    action: "mute" | "remove" | "deafen" | "move",
    targetChannelId?: string,
  ): void;
  react(emoji: string): void;
  setNoiseReduction(on: boolean): void;
  setVolume(personId: string, volume: number): void;
  activeDevice(kind: CallDeviceKind): string;
  pickDevice(kind: CallDeviceKind, deviceId: string): void;
  toggleMic(): void;
  toggleCamera(): void;
  toggleScreen(preset?: ScreenSharePreset): void;
  watch(personId: string, on: boolean): void;
  leave(): void;
}
