import { apiRequest } from "@/api/client";

export interface HubTranscriptionToken {
  token: string;
  seconds: number;
}

const voicePath = (spaceId: string, part: string) =>
  `/spaces/${encodeURIComponent(spaceId)}/core/${part}`;

function voiceToken(spaceId: string, kind: string, signal?: AbortSignal) {
  return apiRequest<HubTranscriptionToken>(voicePath(spaceId, "voice-token"), {
    method: "POST",
    body: JSON.stringify({ kind }),
    signal,
  });
}

export function hubTranscriptionToken(spaceId: string, signal?: AbortSignal) {
  return voiceToken(spaceId, "realtime_scribe", signal);
}

export function hubSpeechToken(spaceId: string, signal?: AbortSignal) {
  return voiceToken(spaceId, "tts_websocket", signal);
}

export const voiceKeyAPI = {
  save: (spaceId: string, key: string) =>
    apiRequest<void>(voicePath(spaceId, "voice-key"), {
      method: "PUT",
      body: JSON.stringify({ key }),
    }),
  remove: (spaceId: string) =>
    apiRequest<void>(voicePath(spaceId, "voice-key"), { method: "DELETE" }),
};

export function elevenLabsTtsWsUrl(
  voiceId: string,
  token: string,
  modelId = "eleven_flash_v2_5",
): string {
  const url = new URL(
    `wss://api.elevenlabs.io/v1/text-to-speech/${encodeURIComponent(voiceId)}/stream-input`,
  );
  url.searchParams.set("model_id", modelId);
  url.searchParams.set("single_use_token", token);
  url.searchParams.set("output_format", "pcm_24000");
  return url.toString();
}

const scribeRealtimeEndpoint = "wss://api.elevenlabs.io/v1/speech-to-text/realtime";

export function scribeRealtimeUrl(token: string, model: string): string {
  const url = new URL(scribeRealtimeEndpoint);
  url.searchParams.set("model_id", model);
  url.searchParams.set("token", token);
  return url.toString();
}
