import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  apiRequest: vi.fn(),
  apiResponse: vi.fn(),
}));

vi.mock("@/api/client", async (original) => ({
  ...(await original<object>()),
  apiRequest: mocks.apiRequest,
  apiResponse: mocks.apiResponse,
}));

import { APIRequestError } from "@/api/client";
import {
  coreCompletion,
  coreRelayRefusal,
  createTranscriptionTokens,
  readServerSentData,
  scribeRealtimeUrl,
  streamCoreCompletion,
  transcriptionRenewMarginMs,
} from "./home_relay";

function streamOf(...chunks: string[]): Response {
  const encoder = new TextEncoder();
  return new Response(
    new ReadableStream<Uint8Array>({
      start(controller) {
        for (const chunk of chunks) controller.enqueue(encoder.encode(chunk));
        controller.close();
      },
    }),
    { status: 200, headers: { "Content-Type": "text/event-stream" } },
  );
}

beforeEach(() => {
  mocks.apiRequest.mockReset();
  mocks.apiResponse.mockReset();
});

afterEach(() => {
  vi.useRealTimers();
});

describe("Core's model calls", () => {
  it("asks the Misty server's relay, never a provider, with the model and messages", async () => {
    mocks.apiRequest.mockResolvedValue({ choices: [{ message: { content: "Hello there" } }] });
    const messages = [{ role: "user" as const, content: "Hi" }];

    await expect(coreCompletion("openrouter/free", messages)).resolves.toBe("Hello there");

    const [path, init] = mocks.apiRequest.mock.calls[0];
    expect(path).toBe("/core/chat/completions");
    expect(init.method).toBe("POST");
    expect(JSON.parse(init.body)).toEqual({ model: "openrouter/free", messages, stream: false });
    expect(new Headers(init.headers).has("Authorization")).toBe(false);
  });

  it("reads a streamed answer as it arrives, across split chunks", async () => {
    mocks.apiResponse.mockResolvedValue(
      streamOf(
        ': OPENROUTER PROCESSING\n\ndata: {"choices":[{"delta":{"content":"Hel"}}]}\n\nda',
        'ta: {"choices":[{"delta":{"content":"lo"}}]}\r\n\r\n',
        "data: [DONE]\n\n",
      ),
    );
    const seen: string[] = [];

    const text = await streamCoreCompletion(
      "anthropic/claude-sonnet-4",
      [{ role: "user", content: "Hi" }],
      (next) => seen.push(next),
    );

    expect(text).toBe("Hello");
    expect(seen).toEqual(["Hel", "Hello"]);
    const [path, init] = mocks.apiResponse.mock.calls[0];
    expect(path).toBe("/core/chat/completions");
    expect(JSON.parse(init.body).stream).toBe(true);
  });

  it("keeps an unfinished event for the next chunk", () => {
    expect(readServerSentData('data: {"a":1}\n\ndata: {"b"')).toEqual({
      events: ['{"a":1}'],
      rest: 'data: {"b"',
    });
  });

  it("tells the server's two refusals apart from other failures", () => {
    expect(coreRelayRefusal(new APIRequestError("no", 403, "core_model_not_allowed"))).toBe(
      "core_model_not_allowed",
    );
    expect(coreRelayRefusal(new APIRequestError("no", 503, "core_unavailable"))).toBe(
      "core_unavailable",
    );
    expect(coreRelayRefusal(new APIRequestError("no", 403, "forbidden"))).toBeNull();
    expect(coreRelayRefusal(new Error("offline"))).toBeNull();
  });
});

describe("speech to text tokens", () => {
  it("connects to ElevenLabs' realtime Scribe with the token, not a key", () => {
    const url = new URL(scribeRealtimeUrl("tok-1", "scribe_v2_realtime"));
    expect(url.origin + url.pathname).toBe("wss://api.elevenlabs.io/v1/speech-to-text/realtime");
    expect(url.searchParams.get("token")).toBe("tok-1");
    expect(url.searchParams.get("model_id")).toBe("scribe_v2_realtime");
    expect(url.searchParams.has("xi-api-key")).toBe(false);
  });

  it("asks the Misty server for each token", async () => {
    mocks.apiRequest.mockResolvedValue({ token: "tok", seconds: 900 });
    const { coreTranscriptionToken } = await import("./home_relay");

    await coreTranscriptionToken();

    const [path, init] = mocks.apiRequest.mock.calls[0];
    expect(path).toBe("/core/transcription-token");
    expect(init.method).toBe("POST");
  });

  it("uses each single-use token once and has the next one ready", async () => {
    let count = 0;
    const fetchToken = vi.fn(async () => ({ token: `tok-${++count}`, seconds: 900 }));
    const tokens = createTranscriptionTokens(fetchToken);

    await expect(tokens.take()).resolves.toBe("tok-1");
    await expect(tokens.take()).resolves.toBe("tok-2");
    expect(fetchToken).toHaveBeenCalledTimes(3);
    tokens.dispose();
  });

  it("renews a waiting token before its 900 seconds run out", async () => {
    vi.useFakeTimers();
    let count = 0;
    const fetchToken = vi.fn(async () => ({ token: `tok-${++count}`, seconds: 900 }));
    const tokens = createTranscriptionTokens(fetchToken);

    await tokens.take();
    await vi.advanceTimersByTimeAsync(0);
    expect(fetchToken).toHaveBeenCalledTimes(2);

    await vi.advanceTimersByTimeAsync(900_000 - transcriptionRenewMarginMs);
    expect(fetchToken).toHaveBeenCalledTimes(3);
    await expect(tokens.take()).resolves.toBe("tok-3");
    tokens.dispose();
  });

  it("stops renewing once speech to text stops", async () => {
    vi.useFakeTimers();
    const fetchToken = vi.fn(async () => ({ token: "tok", seconds: 900 }));
    const tokens = createTranscriptionTokens(fetchToken);

    await tokens.take();
    await vi.advanceTimersByTimeAsync(0);
    tokens.dispose();
    await vi.advanceTimersByTimeAsync(2 * 900_000);

    expect(fetchToken).toHaveBeenCalledTimes(2);
    await expect(tokens.take()).rejects.toThrow();
  });
});
