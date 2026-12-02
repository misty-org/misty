import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.fn();
const supersedeRunQuestions = vi.fn();
vi.mock("@/native/invoke", () => ({ invoke: (...args: unknown[]) => invoke(...args) }));
vi.mock("@/features/agents/local_run", () => ({
  supersedeRunQuestions: (...args: unknown[]) => supersedeRunQuestions(...args),
}));

import { resetSteering, steerResponse } from "./misty_steering";
import type { MistyGet, MistySet } from "@/features/agents/conversations/state/misty_store_updates";

type Message = { id: string; role: string; state?: string; invocationId?: string; content: string };

function harness(initial: Record<string, unknown>) {
  let state = {
    accountId: "acct",
    working: false,
    activeConversationId: "c1",
    invocationConversationId: undefined as string | undefined,
    invocationId: undefined as string | undefined,
    query: "",
    error: "old" as string | null,
    conversations: [] as { id: string; messages: Message[] }[],
    ...initial,
  };
  const get = (() => state) as unknown as MistyGet;
  const set = ((patch: unknown) => {
    const next =
      typeof patch === "function" ? (patch as (s: typeof state) => object)(state) : patch;
    state = { ...state, ...(next as object) };
  }) as MistySet;
  return { get, set, state: () => state };
}

beforeEach(() => {
  resetSteering();
  invoke.mockReset();
  supersedeRunQuestions.mockReset().mockResolvedValue(undefined);
});

describe("steerResponse", () => {
  it("refuses empty text or a chat with nothing running", async () => {
    const { get, set } = harness({ conversations: [{ id: "c1", messages: [] }] });
    await expect(steerResponse(set, get, "  ")).rejects.toThrow(/active task/);
    await expect(steerResponse(set, get, "go on")).rejects.toThrow(/active task/);
    expect(invoke).not.toHaveBeenCalled();
  });

  it("steers the foreground run and queues the words as a message", async () => {
    invoke.mockResolvedValue("7");
    const { get, set, state } = harness({
      working: true,
      invocationId: "run-1",
      query: "go faster",
      conversations: [{ id: "c1", messages: [] }],
    });
    await steerResponse(set, get, "go faster");
    expect(invoke).toHaveBeenCalledWith("agent_run_steer", { runId: "run-1", text: "go faster" });
    expect(supersedeRunQuestions).toHaveBeenCalledWith("acct", "c1", "run-1");
    const messages = state().conversations[0]!.messages;
    expect(messages).toHaveLength(1);
    expect(messages[0]).toMatchObject({
      id: "run-1-steering-7",
      role: "user",
      content: "go faster",
      state: "completed",
    });
    expect(state().query).toBe("");
    expect(state().error).toBeNull();
  });

  it("steers the latest streaming reply of a background chat", async () => {
    invoke.mockResolvedValue("3");
    const { get, set, state } = harness({
      conversations: [
        {
          id: "c2",
          messages: [
            { id: "a", role: "assistant", state: "completed", invocationId: "old", content: "x" },
            { id: "b", role: "assistant", state: "streaming", invocationId: "run-2", content: "" },
          ],
        },
      ],
    });
    await steerResponse(set, get, "also this", "c2");
    expect(invoke).toHaveBeenCalledWith("agent_run_steer", { runId: "run-2", text: "also this" });
    expect(state().conversations[0]!.messages.map((m) => m.id)).toContain("run-2-steering-3");
    expect(state().query).toBe("");
  });

  it("says the task has finished when the run takes no more steering", async () => {
    invoke.mockResolvedValue(null);
    const { get, set } = harness({
      working: true,
      invocationId: "run-1",
      conversations: [{ id: "c1", messages: [] }],
    });
    await expect(steerResponse(set, get, "more")).rejects.toThrow(/finished/);
  });

  it("sends one request for the same words while it is pending, and never duplicates the message", async () => {
    let release: (value: string) => void = () => undefined;
    invoke.mockImplementation(() => new Promise<string>((resolve) => (release = resolve)));
    const { get, set, state } = harness({
      working: true,
      invocationId: "run-1",
      conversations: [{ id: "c1", messages: [] }],
    });
    const first = steerResponse(set, get, "same");
    const second = steerResponse(set, get, "same");
    release("1");
    await Promise.all([first, second]);
    expect(invoke).toHaveBeenCalledTimes(1);
    invoke.mockResolvedValue("1");
    await steerResponse(set, get, "same");
    expect(state().conversations[0]!.messages).toHaveLength(1);
  });

  it("leaves the chat alone when the account changed while steering", async () => {
    const h = harness({
      working: true,
      invocationId: "run-1",
      conversations: [{ id: "c1", messages: [] }],
    });
    invoke.mockImplementation(async () => {
      h.set({ accountId: "other" } as never);
      return "4";
    });
    await steerResponse(h.set, h.get, "hello");
    expect(h.state().conversations[0]!.messages).toHaveLength(0);
  });
});
