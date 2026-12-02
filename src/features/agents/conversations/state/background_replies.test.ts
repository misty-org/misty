import { beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({
  handlers: undefined as undefined | { onEvent(e: unknown): void; onError(e: Error): void },
  stop: vi.fn(),
  apply: vi.fn(),
  flush: vi.fn(),
  settle: vi.fn(),
  sync: false,
}));

vi.mock("@/features/agents/agents_runtime", () => ({
  subscribeAgentsInvocation: (_address: string, handlers: typeof m.handlers) => {
    m.handlers = handlers;
    if (m.sync) handlers!.onEvent({ type: "invocation.completed" });
    return m.stop;
  },
}));
vi.mock("@/features/agents/runs/local-run/local_run_parts", () => ({
  followAddress: (id: string) => `follow:${id}`,
}));
vi.mock("./misty_store_updates", () => ({
  applyGlobalInvocationEvent: m.apply,
  flushStreamedText: m.flush,
  settleConversationMessage: m.settle,
}));
vi.mock("./use_misty_store", async () => {
  const { create } = await import("zustand");
  return { useMistyStore: create(() => ({ conversations: [] as unknown[] })) };
});

import { followReply, isFollowingRun, latestReply } from "./background_replies";
import { useMistyStore } from "./use_misty_store";

const chat = (content: string) => ({
  id: "c1",
  messages: [
    { id: "u", role: "user", content: "q" },
    { id: "m1", role: "assistant", content },
  ],
});

beforeEach(() => {
  m.handlers = undefined;
  m.sync = false;
  for (const fn of [m.stop, m.apply, m.flush, m.settle]) fn.mockReset();
  (useMistyStore as unknown as { setState(s: object): void }).setState({
    conversations: [chat("so far")],
  });
});

describe("background replies", () => {
  it("finds a chat's latest reply", () => {
    expect(latestReply([chat("x")] as never, "c1")?.id).toBe("m1");
    expect(latestReply([], "c1")).toBeUndefined();
  });

  it("follows a run once, applying its events until it completes", () => {
    followReply("c1", "m1", "run-a");
    followReply("c1", "m1", "run-a");
    expect(isFollowingRun("run-a")).toBe(true);
    m.handlers!.onEvent({ type: "response.delta" });
    expect(m.apply).toHaveBeenCalledTimes(1);
    m.handlers!.onEvent({ type: "invocation.completed" });
    expect(m.settle).toHaveBeenCalledWith(expect.anything(), expect.anything(), "c1", "m1", {
      retryable: false,
      state: "completed",
    });
    expect(m.stop).toHaveBeenCalled();
    expect(isFollowingRun("run-a")).toBe(false);
    m.handlers!.onEvent({ type: "response.delta" });
    expect(m.apply).toHaveBeenCalledTimes(1);
  });

  it("settles a failed run with its error and a canceled one with what was said", () => {
    followReply("c1", "m1", "run-b");
    m.handlers!.onEvent({ type: "invocation.failed", error: "Out of credits" });
    expect(m.settle.mock.calls[0]![4]).toMatchObject({
      state: "failed",
      content: "Out of credits",
    });
    followReply("c1", "m1", "run-c");
    m.handlers!.onEvent({ type: "invocation.canceled" });
    expect(m.settle.mock.calls[1]![4]).toMatchObject({ state: "canceled", content: "so far" });
  });

  it("fails with what was said, or the stream's error when nothing was", () => {
    followReply("c1", "m1", "run-d");
    m.handlers!.onError(new Error("stream lost"));
    expect(m.settle.mock.calls[0]![4]).toMatchObject({ state: "failed", content: "so far" });
    (useMistyStore as unknown as { setState(s: object): void }).setState({
      conversations: [chat("")],
    });
    followReply("c1", "m1", "run-e");
    m.handlers!.onError(new Error("stream lost"));
    expect(m.settle.mock.calls[1]![4]).toMatchObject({ content: "stream lost" });
  });

  it("stops at once when the run ended while subscribing", () => {
    m.sync = true;
    followReply("c1", "m1", "run-f");
    expect(m.stop).toHaveBeenCalled();
    expect(isFollowingRun("run-f")).toBe(false);
  });
});
