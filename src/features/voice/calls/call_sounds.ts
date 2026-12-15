import { useSoundPreferences } from "@/shared/lib/sound_preferences";
import { readCallSample, type CallSample } from "./api/call_samples";
import { speakerSink, type SpeakerSink } from "./speaker_sink";

export type CallSound = CallSample;

type Output = SpeakerSink & { context: AudioContext };
let output: Output | null = null;
const buffers = new Map<CallSample, Promise<AudioBuffer>>();

async function playSample(sound: CallSample, signal?: AbortSignal) {
  if (!output) {
    const context = new AudioContext();
    output = { context, ...speakerSink(context) };
  }
  output.wake();
  const { context, destination } = output;
  let buffer = buffers.get(sound);
  if (!buffer) {
    buffer = readCallSample(sound)
      .then((bytes) => context.decodeAudioData(bytes))
      .catch((error) => {
        buffers.delete(sound);
        throw error;
      });
    buffers.set(sound, buffer);
  }
  const decoded = await buffer;
  if (signal?.aborted) return;
  const source = context.createBufferSource();
  source.buffer = decoded;
  source.connect(destination);
  source.start();
  if (!signal) return;
  await new Promise<void>((resolve) => {
    const stop = () => source.stop();
    signal.addEventListener("abort", stop, { once: true });
    source.onended = () => {
      signal.removeEventListener("abort", stop);
      resolve();
    };
  });
}

export function playCallSound(sound: CallSound) {
  if (typeof AudioContext === "undefined") return;
  if (sound !== "message" && !useSoundPreferences.getState().value[sound]) return;
  void playSample(sound).catch(() => undefined);
}

export function previewSound(sound: CallSound, signal: AbortSignal) {
  return playSample(sound, signal);
}
