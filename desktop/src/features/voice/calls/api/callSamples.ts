import agentFinished from "/src-tauri/crates/misty-agents/src/host/sounds/warm_keys_falling.mp3";
import agentNeedsInput from "/src-tauri/crates/misty-agents/src/host/sounds/warm_keys_rising.mp3";
import join from "@/features/voice/calls/sounds/join.mp3";
import leave from "@/features/voice/calls/sounds/leave.mp3";
import message from "@/features/voice/calls/sounds/message.mp3";
import mute from "@/features/voice/calls/sounds/mute.mp3";
import personJoined from "@/features/voice/calls/sounds/person_joined.mp3";
import personLeft from "@/features/voice/calls/sounds/person_left.mp3";
import unmute from "@/features/voice/calls/sounds/unmute.mp3";

const samples = {
  join,
  leave,
  message,
  mute,
  personJoined,
  personLeft,
  unmute,
  agentFinished,
  agentNeedsInput,
};
export type CallSample = keyof typeof samples;

export async function readCallSample(sound: CallSample): Promise<ArrayBuffer> {
  const response = await fetch(samples[sound]);
  if (!response.ok) throw new Error("Couldn’t load call sound");
  return response.arrayBuffer();
}
