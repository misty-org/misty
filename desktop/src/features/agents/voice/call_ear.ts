import { SpeechDetector } from "./speech_detector";
import workletUrl from "./call_ear_worklet.ts?worker&url";

export interface CallEar {
  mute(muted: boolean): void;
  close(): void;
}

/** Holds the microphone open for a call and hands over each stretch of speech once it ends. */
export async function openCallEar(options: {
  microphone: string;
  /** Whether the agent's voice is playing right now. */
  guarded(): boolean;
  onStart(): void;
  onSpeech(samples: Int16Array): void;
  onLost(): void;
}): Promise<CallEar> {
  const stream = await navigator.mediaDevices.getUserMedia({
    audio: {
      ...(options.microphone ? { deviceId: { ideal: options.microphone } } : {}),
      channelCount: 1,
      echoCancellation: true,
      noiseSuppression: true,
      autoGainControl: true,
    },
  });
  const tracks = stream.getAudioTracks();
  const context = new AudioContext({ sampleRate: 16_000 });
  const detector = new SpeechDetector();
  let muted = false;
  let closed = false;
  const close = () => {
    if (closed) return;
    closed = true;
    for (const track of tracks) track.stop();
    void context.close().catch(() => undefined);
  };
  try {
    await context.audioWorklet.addModule(workletUrl);
    const node = new AudioWorkletNode(context, "misty-call-ear");
    node.port.onmessage = ({ data }: MessageEvent<Int16Array>) => {
      if (closed || muted) return;
      const heard = detector.push(data, options.guarded());
      if (heard?.type === "start") options.onStart();
      else if (heard) options.onSpeech(heard.samples);
    };
    context.createMediaStreamSource(stream).connect(node);
    // Its output is silent. Being connected is what keeps it running.
    node.connect(context.destination);
    await context.resume();
  } catch (error) {
    close();
    throw error;
  }
  for (const track of tracks) {
    track.addEventListener("ended", () => {
      if (closed) return;
      close();
      options.onLost();
    });
  }
  return {
    mute(next) {
      muted = next;
      for (const track of tracks) track.enabled = !next;
      detector.reset();
    },
    close,
  };
}
