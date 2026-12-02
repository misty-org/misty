import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

type Message = {
  role: string;
  invocationId?: string;
  content: string;
  state?: string;
  progress?: unknown[];
};
type State = { working: boolean; conversations: { id: string; messages: Message[] }[] };

const host = vi.hoisted(() => {
  let state: State = { working: false, conversations: [] };
  const listeners = new Set<(state: State) => void>();
  return {
    store: {
      getState: () => state,
      setState: (next: Partial<State>) => {
        state = { ...state, ...next };
        for (const listener of [...listeners]) listener(state);
      },
      subscribe: (listener: (state: State) => void) => {
        listeners.add(listener);
        return () => listeners.delete(listener);
      },
      reset: () => {
        state = { working: false, conversations: [] };
        listeners.clear();
      },
    },
    handOffs: [] as Record<string, unknown>[],
    uploads: [] as { name: string; type: string; options: unknown }[],
    canceled: [] as string[],
    handOffGate: undefined as Promise<void> | undefined,
  };
});

vi.mock("@/features/agents/conversations/state/use_misty_store", () => ({
  useMistyStore: host.store,
}));
vi.mock("@/features/agents/agents_runtime", () => ({
  runtimeAiAPI: {
    cancelInvocation: vi.fn(async (id: string) => {
      host.canceled.push(id);
    }),
  },
}));
vi.mock("@/features/agents/tutor/cursor/tutor_handoff", () => ({
  handoffAgents: () => [{ id: "ada", name: "Ada" }],
  handOff: vi.fn(async (input: Record<string, unknown>) => {
    host.handOffs.push(input);
    await host.handOffGate;
    return { invocationId: "inv-1", conversationId: "conv-1" };
  }),
}));
vi.mock("@/features/agents/conversations/composer/misty_image_attachments", () => ({
  uploadMistyImage: vi.fn(async (file: File, options: unknown) => {
    host.uploads.push({ name: file.name, type: file.type, options });
    return { id: file.name };
  }),
}));

import type { AgentProfile } from "@/shared/schemas";
import { agentCallGreeting, agentCallTurn, callAgents } from "./agent_call_turn";

const agent = { id: "ada", name: "Ada" } as AgentProfile;

const reply = (patch: Partial<Message>) =>
  host.store.setState({
    conversations: [
      {
        id: "conv-1",
        messages: [
          { role: "user", content: "hi" },
          { role: "assistant", invocationId: "inv-1", content: "", ...patch },
        ],
      },
    ],
  });

beforeEach(() => {
  host.store.reset();
  host.handOffs = [];
  host.uploads = [];
  host.canceled = [];
  host.handOffGate = undefined;
});
afterEach(() => {
  vi.useRealTimers();
});

describe("agentCallTurn", () => {
  it("speaks each finished sentence of the reply as it streams, then ends when it completes", async () => {
    const heard: string[] = [];
    const turn = agentCallTurn(agent, "Find the report", {
      asker: "Sam",
      conversationId: "conv-1",
      onSentence: (sentence) => heard.push(sentence),
    });
    await vi.waitFor(() => expect(host.handOffs).toHaveLength(1));
    const input = host.handOffs[0]!;
    expect(input).toMatchObject({
      agent,
      shown: "Find the report",
      interactionMode: "team",
      permissionMode: "ask",
      conversationId: "conv-1",
    });
    expect(input.instruction).toContain("Sam (someone in the call with your person)");
    expect(input.attachments).toBeUndefined();
    reply({ content: "On it. Looking", state: "running" });
    expect(heard).toEqual(["On it."]);
    reply({ content: "On it. Looking now", state: "running", progress: [{}] });
    expect(heard).toEqual(["On it.", "Looking now"]);
    reply({
      content: "On it. Looking now. Found it in Files.",
      state: "completed",
      progress: [{}],
    });
    await turn.finished;
    expect(heard).toEqual(["On it.", "Looking now", ". Found it in Files."]);
  });

  it("sends the pictures shown with what was said", async () => {
    const turn = agentCallTurn(agent, "Look at this", {
      frames: [
        { picture: new Blob(["a"], { type: "image/png" }), of: "screen" },
        { picture: new Blob(["b"]), of: "camera" },
      ],
      conversationId: "c",
      onSentence: () => undefined,
    });
    await vi.waitFor(() => expect(host.handOffs).toHaveLength(1));
    expect(host.uploads).toEqual([
      { name: "Screen 1.jpg", type: "image/png", options: { conversationId: "c" } },
      { name: "Camera 2.jpg", type: "image/jpeg", options: { conversationId: "c" } },
    ]);
    expect(host.handOffs[0]!.instruction).toContain(
      "The pictures with this are what they showed you as they said it: their shared screen and their camera.",
    );
    expect(host.handOffs[0]!.attachments).toHaveLength(2);
    expect(host.handOffs[0]!.permissionMode).toBeUndefined();
    turn.stop();
    await turn.finished;
  });

  it("fails the turn when the reply fails", async () => {
    const turn = agentCallTurn(agent, "Go", { onSentence: () => undefined });
    await vi.waitFor(() => expect(host.handOffs).toHaveLength(1));
    reply({ content: "", state: "failed" });
    await expect(turn.finished).rejects.toThrow("Ada couldn’t finish that.");
  });

  it("gives up when no reply comes in time", async () => {
    vi.useFakeTimers();
    const turn = agentCallTurn(agent, "Go", { onSentence: () => undefined });
    await vi.waitFor(() => expect(host.handOffs).toHaveLength(1));
    const failed = expect(turn.finished).rejects.toThrow("Ada took too long.");
    await vi.advanceTimersByTimeAsync(10 * 60 * 1000);
    await failed;
  });

  it("waits for the agent's turn already running before handing off", async () => {
    host.store.setState({ working: true });
    const turn = agentCallTurn(agent, "Next", { onSentence: () => undefined });
    await Promise.resolve();
    expect(host.handOffs).toHaveLength(0);
    host.store.setState({ working: false });
    await vi.waitFor(() => expect(host.handOffs).toHaveLength(1));
    turn.stop();
    await turn.finished;
    expect(host.canceled).toEqual(["inv-1"]);
  });

  it("never hands off once stopped while waiting", async () => {
    host.store.setState({ working: true });
    const turn = agentCallTurn(agent, "Next", { onSentence: () => undefined });
    turn.stop();
    turn.stop();
    host.store.setState({ working: true });
    await turn.finished;
    expect(host.handOffs).toHaveLength(0);
  });

  it("cancels a run that starts after the turn was stopped", async () => {
    let open = () => {};
    host.handOffGate = new Promise((resolve) => (open = resolve));
    const heard: string[] = [];
    const turn = agentCallTurn(agent, "Go", { onSentence: (s) => heard.push(s) });
    await vi.waitFor(() => expect(host.handOffs).toHaveLength(1));
    turn.stop();
    open();
    await turn.finished;
    expect(host.canceled).toEqual(["inv-1"]);
    expect(heard).toEqual([]);
  });
});

describe("agentCallGreeting", () => {
  it("greets a person who called the agent", async () => {
    const turn = agentCallGreeting(agent, "alone", { onSentence: () => undefined });
    await vi.waitFor(() => expect(host.handOffs).toHaveLength(1));
    expect(host.handOffs[0]).toMatchObject({ shown: "Started a call" });
    reply({ content: "Hi there.", state: "completed" });
    await turn.finished;
  });

  it("says hello to a group", async () => {
    const turn = agentCallGreeting(agent, "group", { onSentence: () => undefined });
    await vi.waitFor(() => expect(host.handOffs).toHaveLength(1));
    expect(host.handOffs[0]).toMatchObject({ shown: "Brought Ada into a call" });
    reply({ content: "", state: "canceled" });
    await expect(turn.finished).rejects.toThrow("couldn’t finish");
  });

  it("lists the agents that can be called", () => {
    expect(callAgents()).toEqual([{ id: "ada", name: "Ada" }]);
  });
});
