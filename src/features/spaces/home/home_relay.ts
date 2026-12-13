import type { CoreToolDefinition } from "@misty/sdk";
import { APIRequestError, apiRequest, apiResponse } from "@/api/client";

export interface CoreToolCall {
  id: string;
  type: "function";
  function: {
    name: string;
    arguments: string;
  };
}

export interface CoreChatMessage {
  role: "system" | "user" | "assistant" | "tool";
  content: string | null;
  tool_calls?: CoreToolCall[];
  tool_call_id?: string;
  name?: string;
}

export interface CoreCompletionResult {
  text: string;
  toolCalls: CoreToolCall[];
}

export type CoreRelayRefusal = "core_model_not_allowed" | "core_unavailable";

export function coreRelayRefusal(error: unknown): CoreRelayRefusal | null {
  if (!(error instanceof APIRequestError)) return null;
  if (error.status === 403 && error.code === "core_model_not_allowed") return error.code;
  if (error.status === 503 && error.code === "core_unavailable") return error.code;
  return null;
}

interface CompletionToolCallDelta {
  index?: number;
  id?: string;
  type?: string;
  function?: { name?: string; arguments?: string };
}

interface CompletionChoice {
  message?: { content?: unknown; tool_calls?: CoreToolCall[] };
  delta?: { content?: unknown; tool_calls?: CompletionToolCallDelta[] };
}

function choiceText(value: unknown, part: "message" | "delta"): string {
  const choices = (value as { choices?: CompletionChoice[] } | null)?.choices;
  const content = choices?.[0]?.[part]?.content;
  return typeof content === "string" ? content : "";
}

const completionsPath = "/core/chat/completions";

export async function coreCompletion(
  model: string,
  messages: CoreChatMessage[],
  signal?: AbortSignal,
): Promise<string> {
  const answer = await apiRequest<unknown>(completionsPath, {
    method: "POST",
    body: JSON.stringify({ model, messages, stream: false }),
    signal,
  });
  return choiceText(answer, "message");
}

export function readServerSentData(buffer: string): { events: string[]; rest: string } {
  const normalized = buffer.replace(/\r\n/g, "\n");
  const blocks = normalized.split("\n\n");
  const rest = blocks.pop() ?? "";
  const events = blocks
    .map((block) =>
      block
        .split("\n")
        .filter((line) => line.startsWith("data:"))
        .map((line) => line.slice(5).replace(/^ /, ""))
        .join("\n"),
    )
    .filter((data) => data.length > 0);
  return { events, rest };
}

export async function streamCoreCompletionWithTools(
  model: string,
  messages: CoreChatMessage[],
  options: {
    tools?: readonly CoreToolDefinition[];
    onText?: (text: string) => void;
    signal?: AbortSignal;
  } = {},
): Promise<CoreCompletionResult> {
  const payload: Record<string, unknown> = {
    model,
    messages,
    stream: true,
    ...(options.tools?.length ? { tools: options.tools } : {}),
  };
  const response = await apiResponse(completionsPath, {
    method: "POST",
    headers: { Accept: "text/event-stream" },
    body: JSON.stringify(payload),
    signal: options.signal,
  });
  if (!response.body) return { text: "", toolCalls: [] };
  const reader = response.body.getReader();
  const decoder = new TextDecoder();
  let buffer = "";
  let text = "";
  const calls = new Map<number, CoreToolCall>();
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    const { events, rest } = readServerSentData(buffer + decoder.decode(value, { stream: true }));
    buffer = rest;
    for (const data of events) {
      if (data === "[DONE]") {
        await reader.cancel();
        return {
          text,
          toolCalls: [...calls.entries()]
            .sort((a, b) => a[0] - b[0])
            .map(([, call]) => call),
        };
      }
      let parsed: unknown;
      try {
        parsed = JSON.parse(data);
      } catch {
        continue;
      }
      const choice = (parsed as { choices?: CompletionChoice[] } | null)?.choices?.[0];
      const piece = typeof choice?.delta?.content === "string" ? choice.delta.content : "";
      if (piece) {
        text += piece;
        options.onText?.(text);
      }
      const toolDeltas = choice?.delta?.tool_calls;
      if (Array.isArray(toolDeltas)) {
        for (const delta of toolDeltas) {
          const idx = typeof delta.index === "number" ? delta.index : 0;
          const existing = calls.get(idx) ?? {
            id: delta.id || `call_${idx}`,
            type: "function" as const,
            function: { name: "", arguments: "" },
          };
          if (delta.id) existing.id = delta.id;
          if (delta.function?.name) existing.function.name += delta.function.name;
          if (delta.function?.arguments) existing.function.arguments += delta.function.arguments;
          calls.set(idx, existing);
        }
      }
    }
  }
  return {
    text,
    toolCalls: [...calls.entries()]
      .sort((a, b) => a[0] - b[0])
      .map(([, call]) => call),
  };
}

export async function streamCoreCompletion(
  model: string,
  messages: CoreChatMessage[],
  onText: (text: string) => void,
  signal?: AbortSignal,
): Promise<string> {
  const result = await streamCoreCompletionWithTools(model, messages, { onText, signal });
  return result.text;
}

export interface CoreTranscriptionToken {
  token: string;
  seconds: number;
}

export function coreTranscriptionToken(signal?: AbortSignal): Promise<CoreTranscriptionToken> {
  return apiRequest<CoreTranscriptionToken>("/core/transcription-token", {
    method: "POST",
    signal,
  });
}

export function coreSpeechToken(signal?: AbortSignal): Promise<CoreTranscriptionToken> {
  return apiRequest<CoreTranscriptionToken>("/core/speech-token", {
    method: "POST",
    signal,
  });
}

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

export interface TranscriptionTokens {
  take(): Promise<string>;
  dispose(): void;
}

export const transcriptionRenewMarginMs = 60_000;

export function createTranscriptionTokens(
  fetchToken: (signal?: AbortSignal) => Promise<CoreTranscriptionToken> = coreTranscriptionToken,
  now: () => number = Date.now,
): TranscriptionTokens {
  let ready: Promise<{ token: string; expiresAt: number }> | null = null;
  let renewal: ReturnType<typeof setTimeout> | null = null;
  let controller = new AbortController();
  let disposed = false;

  const clearRenewal = () => {
    if (renewal) clearTimeout(renewal);
    renewal = null;
  };

  const fetchNext = () => {
    clearRenewal();
    const requestedAt = now();
    const pending = fetchToken(controller.signal).then(({ token, seconds }) => {
      const expiresAt = requestedAt + seconds * 1000;
      if (!disposed) {
        const wait = Math.max(0, expiresAt - transcriptionRenewMarginMs - now());
        renewal = setTimeout(() => {
          if (ready === pending) ready = fetchNext();
        }, wait);
      }
      return { token, expiresAt };
    });
    pending.catch(() => {
      if (ready === pending) ready = null;
    });
    return pending;
  };

  return {
    async take() {
      if (disposed) throw new Error("Speech to text has stopped.");
      ready ??= fetchNext();
      let held = await ready;
      if (held.expiresAt - now() <= transcriptionRenewMarginMs) {
        ready = fetchNext();
        held = await ready;
      }
      ready = fetchNext();
      return held.token;
    },
    dispose() {
      disposed = true;
      clearRenewal();
      controller.abort();
      controller = new AbortController();
      ready = null;
    },
  };
}
