import { afterEach, describe, expect, it, vi } from "vitest";
import type { AiInvocationEvent } from "@/features/agents/runs/invocations";
import {
  applyGlobalInvocationEvent,
  flushStreamedText,
  type MistyGet,
  type MistySet,
} from "@/features/agents/conversations/state/misty_store_updates";
import type { MistyState } from "@/features/agents/conversations/state/misty_state";
import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";

function store(message: Partial<GlobalAiMessage> = {}) {
  let current = {
    invocationId: "inv",
    working: true,
    error: "old",
    conversations: [
      {
        id: "c1",
        title: "Chat",
        createdAt: "2026-11-30T00:00:00.000Z",
        updatedAt: "2026-11-30T00:00:00.000Z",
        messages: [
          {
            id: "m1",
            role: "assistant",
            mode: "ask",
            content: "",
            createdAt: "2026-11-30T00:00:00.000Z",
            state: "pending",
            ...message,
          },
        ],
      },
    ],
  } as unknown as MistyState;
  const set: MistySet = (partial) => {
    current = { ...current, ...(typeof partial === "function" ? partial(current) : partial) };
  };
  const get: MistyGet = () => current;
  const send = (event: Record<string, unknown>) =>
    applyGlobalInvocationEvent(set, get, "c1", "m1", { id: "e", ...event } as AiInvocationEvent);
  const reply = () => current.conversations[0]!.messages.find((m) => m.id === "m1")!;
  return { send, reply, state: () => current, messages: () => current.conversations[0]!.messages };
}

afterEach(() => flushStreamedText());

describe("a turn's events on the reply", () => {
  it("turns tool events into steps, with the text written before a step kept as a note", () => {
    const { send, reply } = store({ content: "Looking at the code." });
    send({
      type: "tool.started",
      toolCallId: "t1",
      toolName: "Read",
      args: { file_path: "/a.ts" },
    });
    expect(reply().content).toBe("");
    expect(reply().progress).toEqual([
      { type: "note", text: "Looking at the code." },
      {
        type: "tool",
        id: "t1",
        name: "Read",
        state: "running",
        args: { file_path: "/a.ts" },
        startedAt: expect.any(Number),
      },
    ]);
    send({ type: "tool.completed", toolCallId: "t1", toolName: "Read", durationMs: 40 });
    send({ type: "tool.started", toolCallId: "t2", toolName: "Bash" });
    send({ type: "tool.failed", toolCallId: "t2", toolName: "Bash", error: "exit 1" });
    const tools = reply().progress!.filter((item) => item.type === "tool");
    expect(tools).toMatchObject([
      { id: "t1", state: "completed", durationMs: 40 },
      { id: "t2", state: "failed", error: "exit 1" },
    ]);
  });

  it("ignores a sub-agent's own steps starting under a parent step", () => {
    const { send, reply } = store();
    send({ type: "tool.started", toolCallId: "t1", toolName: "Task" });
    send({ type: "tool.started", toolCallId: "t9", toolName: "Read", parentToolCallId: "t1" });
    expect(reply().progress!.map((item) => (item.type === "tool" ? item.id : "note"))).toEqual([
      "t1",
    ]);
  });

  it("fills in what a step acted on from its details", () => {
    const { send, reply } = store();
    send({ type: "tool.started", toolCallId: "t1", toolName: "Edit" });
    send({
      type: "tool.detail",
      toolCallId: "t1",
      toolName: "Edit",
      activity: { input: { file_path: "/src/workers.rs" } },
    });
    expect(reply().progress![0]).toMatchObject({ path: "/src/workers.rs" });
  });

  it("shows the status line while the agent works, then settles when the turn completes", () => {
    const { send, reply, state } = store();
    send({ type: "assistant.status", text: "Running npm test" });
    expect(reply()).toMatchObject({ activity: "Running npm test", state: "pending" });
    send({ type: "assistant.status", phase: "thinking" });
    expect(reply().activity).toBe("thinking");
    send({ type: "invocation.completed", durationMs: 1200, model: "opus" });
    expect(reply()).toMatchObject({
      state: "completed",
      durationMs: 1200,
      model: "opus",
      retryable: false,
      activity: undefined,
    });
    expect(state().working).toBe(false);
  });

  it("works out how long a turn took when the engine doesn't say", () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-11-30T00:00:05.000Z"));
    const { send, reply } = store();
    send({ type: "invocation.completed" });
    expect(reply().durationMs).toBe(5000);
    vi.useRealTimers();
  });

  it("shows a failed turn's error and offers to try again, ending running steps", () => {
    const { send, reply, state } = store({ content: "half" });
    send({ type: "tool.started", toolCallId: "t1", toolName: "Bash" });
    send({ type: "invocation.failed", error: "The engine stopped" });
    expect(reply()).toMatchObject({
      content: "The engine stopped",
      state: "failed",
      retryable: true,
    });
    expect(reply().progress!.find((item) => item.type === "tool")).not.toMatchObject({
      state: "running",
    });
    expect(state()).toMatchObject({ working: false, error: null });
  });

  it("keeps what was written when the person stops a turn", () => {
    const { send, reply } = store();
    send({ type: "response.delta", delta: "So far" });
    send({ type: "invocation.canceled" });
    expect(reply()).toMatchObject({ content: "So far", state: "canceled", retryable: false });
  });

  it("adds a steering message once, then marks it received", () => {
    const { send, messages } = store();
    send({ type: "user.steering", id: "s1", text: "Use tabs" });
    send({ type: "user.steering", id: "s1", text: "Use tabs" });
    expect(messages().filter((m) => m.role === "user")).toHaveLength(1);
    expect(messages()[1]).toMatchObject({
      id: "inv-steering-s1",
      content: "Use tabs",
      activity: "Queued for the next safe boundary",
    });
    send({ type: "steering.received", messages: [{ sequence: "s1", text: "Use tabs" }] });
    expect(messages()[1]!.activity).toBe("Received by the agent");
  });

  it("keeps each source once among the reply's citations", () => {
    const { send, reply } = store();
    const citation = { id: "n1", title: "Plan", href: "/n1", kind: "note" };
    send({ type: "citation", citation });
    send({ type: "citation", citation: { ...citation, title: "Plan v2" } });
    expect(reply().citations).toEqual([{ ...citation, title: "Plan v2" }]);
  });

  it("keeps earlier usage numbers the engine leaves out of an update", () => {
    const { send, reply } = store();
    send({ type: "usage.updated", input: 100, output: 20, used: 120, window: 200000 });
    send({ type: "usage.updated", output: 50, model: "sonnet" });
    expect(reply().usage).toMatchObject({ input: 100, output: 50, used: 120, window: 200000 });
    expect(reply().model).toBe("sonnet");
  });

  it("names the chat and keeps its notes when the run says so", () => {
    const { send, state } = store();
    send({ type: "conversation.title", text: "Pricing audit" });
    send({ type: "conversation.notes", data: { summary: "x" } });
    expect(state().conversations[0]).toMatchObject({
      title: "Pricing audit",
      historyNotes: { summary: "x" },
    });
  });

  it("puts a screen request, a notebook and sub-agents on the reply", () => {
    const { send, reply } = store();
    send({ type: "screen.request", screenRequest: { id: "r1", reason: "See the page" } });
    send({ type: "notebook.updated", notebook: { plan: "p", findings: "f" } });
    send({
      type: "delegation.updated",
      delegation: { children: [{ invocationId: "k", goal: "g", state: "running" }] },
    });
    send({ type: "app.request", appRequest: { id: "a1" } });
    expect(reply().screenRequest).toMatchObject({ id: "r1", state: "pending" });
    expect(reply().notebook).toEqual({ plan: "p", findings: "f" });
    expect(reply().subagents).toHaveLength(1);
    expect(reply().appRequest).toEqual({ id: "a1" });
  });

  it("replaces streamed text with the agent's final words", () => {
    const { send, reply } = store();
    send({ type: "response.delta", delta: "draft" });
    send({ type: "assistant.message", text: "Done." });
    expect(reply()).toMatchObject({ content: "Done.", state: "streaming" });
  });
});
