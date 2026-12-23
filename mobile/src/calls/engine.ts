import type { ActiveCall } from "@misty/work/calls/call_store";
import type { CallControls, CallVideo } from "@misty/work/calls/call_types";
import type { ComponentType } from "react";
import { callServer } from "@/model/sample_voice";
import { sampleEngine } from "./sample_engine";

export type Speaker = "speaker" | "earpiece" | "headset" | "bluetooth";

/** What carries a call's sound and pictures. Every page draws from its `CallControls` and nothing else. */
export type CallEngine = {
  /** Holds the call while it is mounted. It draws nothing. */
  Session: ComponentType<{ call: ActiveCall; maxPeople: number; onControls: (controls: CallControls) => void }>;
  /** A camera, or with `whole` a shared screen. `mirror` is for the person's own front camera. */
  Picture: ComponentType<{ video: CallVideo; mirror?: boolean; whole?: boolean }>;
  /** The person's own camera before the call. */
  OwnCamera: ComponentType<{ onFail: () => void }>;
  /** Opens iOS's list of speakers and headphones. */
  pickSpeaker: () => void;
  /** What a call can be heard on, on Android, and hearing it there. */
  speakers: () => Promise<Speaker[]>;
  hearOn: (speaker: Speaker) => void;
  /** Changes between the front and the back camera. */
  flipCamera: () => void;
};

// Invented calls until the phone signs in. The live engine is only loaded for real ones, since it needs its part of the native app.
export const engine: CallEngine = callServer ? (require("./live_engine") as typeof import("./live_engine")).liveEngine : sampleEngine;
