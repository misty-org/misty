import { coreSpeechToken, elevenLabsTtsWsUrl } from "@/features/spaces";

export const CORE_AUDIO_TRACK_NAME = "core";
export const DEFAULT_CORE_VOICE_ID = "21m00Tcm4TlvDq8ikWAM"; // ElevenLabs Rachel

/**
 * Splits streaming text into speakable sentence chunks as early as possible
 * so speech audio starts well under 2 seconds.
 */
export function takeCompleteSentences(buffer: string): { sentences: string[]; rest: string } {
  const sentences: string[] = [];
  let remaining = buffer;
  const boundary = /([.!?\n]+)\s+/;
  for (;;) {
    const match = boundary.exec(remaining);
    if (!match) break;
    const end = match.index + match[0].length;
    const piece = remaining.slice(0, end).trim();
    if (piece) sentences.push(piece);
    remaining = remaining.slice(end);
  }
  return { sentences, rest: remaining };
}

export interface CoreSpeechStream {
  pushText(chunk: string): void;
  flush(): Promise<void>;
  stop(): void;
  readonly mediaStreamTrack: MediaStreamTrack | null;
}

/**
 * Opens an ElevenLabs single-use tts_websocket stream and routes decoded 24kHz PCM audio
 * into a MediaStreamAudioDestinationNode so the speaker's app can publish it as a second
 * LiveKit audio track named "core".
 */
export async function openCoreSpeechStream(options: {
  voiceId?: string;
  fetchToken?: () => Promise<{ token: string; seconds: number }>;
  onEnd?: () => void;
}): Promise<CoreSpeechStream> {
  const voiceId = options.voiceId?.trim() || DEFAULT_CORE_VOICE_ID;
  const { token } = await (options.fetchToken ?? coreSpeechToken)();
  const wsUrl = elevenLabsTtsWsUrl(voiceId, token);

  const AudioCtx =
    typeof window !== "undefined"
      ? window.AudioContext || (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext
      : undefined;
  const ctx = AudioCtx ? new AudioCtx({ sampleRate: 24_000 }) : null;
  const dest = ctx ? ctx.createMediaStreamDestination() : null;
  let nextPlayTime = ctx ? ctx.currentTime : 0;
  let stopped = false;
  let textBuffer = "";
  let doneResolve: (() => void) | null = null;

  const ws = new WebSocket(wsUrl);
  const ready = new Promise<void>((resolve, reject) => {
    ws.onopen = () => {
      ws.send(JSON.stringify({ text: " ", voice_settings: { stability: 0.5, similarity_boost: 0.75 } }));
      resolve();
    };
    ws.onerror = () => reject(new Error("Could not connect to ElevenLabs speech stream."));
  });

  ws.onmessage = (event) => {
    if (stopped || !ctx || !dest) return;
    try {
      const msg = JSON.parse(String(event.data)) as { audio?: string; isFinal?: boolean };
      if (msg.audio) {
        const binary = atob(msg.audio);
        const bytes = new Uint8Array(binary.length);
        for (let i = 0; i < binary.length; i += 1) bytes[i] = binary.charCodeAt(i);
        const int16 = new Int16Array(bytes.buffer);
        const audioBuf = ctx.createBuffer(1, int16.length, 24_000);
        const channel = audioBuf.getChannelData(0);
        for (let i = 0; i < int16.length; i += 1) channel[i] = int16[i]! / 32768;
        const source = ctx.createBufferSource();
        source.buffer = audioBuf;
        source.connect(dest);
        // Also play locally so the speaker hears Core too.
        source.connect(ctx.destination);
        const startAt = Math.max(ctx.currentTime, nextPlayTime);
        source.start(startAt);
        nextPlayTime = startAt + audioBuf.duration;
      }
      if (msg.isFinal) {
        const waitMs = Math.max(0, (nextPlayTime - ctx.currentTime) * 1000);
        setTimeout(() => {
          doneResolve?.();
          options.onEnd?.();
        }, waitMs);
      }
    } catch {
      // Ignore malformed frames
    }
  };

  ws.onclose = () => {
    doneResolve?.();
  };

  await ready;

  const sendSentence = (sentence: string) => {
    if (stopped || ws.readyState !== WebSocket.OPEN) return;
    ws.send(JSON.stringify({ text: `${sentence} `, try_trigger_generation: true }));
  };

  return {
    get mediaStreamTrack() {
      return dest?.stream.getAudioTracks()[0] ?? null;
    },
    pushText(chunk: string) {
      if (stopped) return;
      textBuffer += chunk;
      const { sentences, rest } = takeCompleteSentences(textBuffer);
      textBuffer = rest;
      for (const s of sentences) sendSentence(s);
    },
    async flush() {
      if (stopped) return;
      if (textBuffer.trim()) {
        sendSentence(textBuffer.trim());
        textBuffer = "";
      }
      if (ws.readyState === WebSocket.OPEN) {
        ws.send(JSON.stringify({ text: "" }));
      }
      await new Promise<void>((resolve) => {
        doneResolve = resolve;
        setTimeout(resolve, 15_000);
      });
    },
    stop() {
      if (stopped) return;
      stopped = true;
      doneResolve?.();
      try {
        ws.close();
      } catch {
        // ignore
      }
      void ctx?.close().catch(() => undefined);
    },
  };
}
