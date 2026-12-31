import type { AudioCaptureOptions, LocalAudioTrack, Room, RoomOptions } from "livekit-client";
import type { SpaceRequest } from "../spaces/spaceRequest";
import type { VoicePresence } from "./voicePresence";

export type CallDeviceKind = "audioinput" | "audiooutput" | "videoinput";

/** What someone last chose for their own sound in a call. */
export interface CallAudio {
  muted: boolean;
  deafened: boolean;
}

interface Setting<T> {
  value: T;
  set(next: T | ((current: T) => T)): void;
}

/** A choice the device keeps. */
export interface SavedSetting<T> {
  <Picked>(pick: (state: Setting<T>) => Picked): Picked;
  getState(): Setting<T>;
}

export type CallSound = "join" | "leave" | "mute" | "unmute" | "personJoined" | "personLeft";

/** What a call needs from the app it runs in. The rest of a call is the same everywhere. */
export interface CallHome {
  request: SpaceRequest;
  /** Sends over the connection that carries who is in which voice channel. */
  send(message: Record<string, unknown>): unknown;
  presence: VoicePresence;
  notify(notice: { message: string; tone?: "error" }): void;
  play(sound: CallSound): void;
  /** Whether someone may mute and remove people in this Space's calls. */
  moderates(spaceId: string, userId: string): boolean;
  /** Fetches what `moderates` answers from. */
  prepareModerators(spaceId: string): void;
  audio: SavedSetting<CallAudio>;
  noiseReduction: SavedSetting<boolean>;
  device: Record<CallDeviceKind, SavedSetting<string>>;
  canPickSpeaker(): boolean;
  /** Where to allow the microphone, said after "Misty isn’t allowed to use the microphone." */
  microphoneHint(): string;
  /** How the microphone is opened with noise reduction on or off. */
  microphone(noiseReduction: boolean): AudioCaptureOptions;
  /** Reduces noise in the app itself, where the system doesn't do it. */
  filterNoise?(track: LocalAudioTrack, on: boolean): Promise<void>;
  /** The call is over, so the filter can rest. */
  restNoiseFilter?(): void;
  room?: RoomOptions;
  /** The system's own screen picker brings the screen's sound along. */
  screenPickerHasSound?(): boolean;
  /** Sends the screen's sound where the system's picker doesn't. */
  shareScreenSound?(room: Room, onStopped: () => void): Promise<() => Promise<void>> | undefined;
}

let current: CallHome | null = null;

/** Each app says once what its calls run in. */
export function provideCalls(home: CallHome): void {
  current = home;
}

export function peekCallHome(): CallHome | null {
  return current;
}

export function callHome(): CallHome {
  if (!current) throw new Error("This app hasn't said what its calls run in.");
  return current;
}
