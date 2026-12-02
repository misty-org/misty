import { beforeEach, describe, expect, it, vi } from "vitest";

type HearingEvent = { kind: "heard"; text: string } | { kind: "failed"; error: string };
type RunInput = {
  key: string;
  session: string;
  prompt: string;
  onStarted?: (id: string) => void;
  onText?: (text: string) => void;
};

const host = vi.hoisted(() => ({
  hearing: [] as { emit: (event: HearingEvent) => void; pushed: string[]; stopped: number }[],
  hearFails: undefined as Error | undefined,
  readings: [] as { added: string[]; ended: boolean; voice?: string }[],
  runs: [] as RunInput[],
  finishRun: [] as ((result: { runId: string; text: string; error?: string }) => void)[],
  warmed: [] as Record<string, unknown>[],
  stoppedRuns: [] as string[],
  said: [] as [string, string | undefined][],
  stopSaying: 0,
  copied: [] as string[],
  muted: false,
}));

vi.mock("@/native/invoke", () => ({ invoke: vi.fn(async () => []) }));
vi.mock("@/features/voice", () => ({
  hear: vi.fn(async (onEvent: (event: HearingEvent) => void) => {
    if (host.hearFails) throw host.hearFails;
    const entry = { emit: onEvent, pushed: [] as string[], stopped: 0 };
    host.hearing.push(entry);
    return {
      push: (_input: string, pcm: string) => entry.pushed.push(pcm),
      stop: async () => {
        entry.stopped++;
      },
    };
  }),
  openReading: vi.fn((voice?: string) => {
    const reading = { added: [] as string[], ended: false, voice };
    host.readings.push(reading);
    return {
      add: (sentence: string) => reading.added.push(sentence),
      started: () => reading.added.length,
      onBegin: () => () => undefined,
      end: async () => {
        reading.ended = true;
      },
    };
  }),
  outputMuted: vi.fn(async () => host.muted),
  copyAnswer: vi.fn(async (words: string) => {
    host.copied.push(words);
  }),
  say: vi.fn(async (text: string, voice?: string) => {
    host.said.push([text, voice]);
  }),
  stopSaying: vi.fn(async () => {
    host.stopSaying++;
  }),
}));
vi.mock("@/features/agents/engines/engine_run", () => ({
  runOnEngine: vi.fn(
    (input: RunInput) =>
      new Promise((resolve) => {
        host.runs.push(input);
        input.onStarted?.(`run-${host.runs.length}`);
        host.finishRun.push(resolve);
      }),
  ),
  warmEngine: vi.fn(async (input: Record<string, unknown>) => {
    host.warmed.push(input);
  }),
  stopEngineRun: vi.fn(async (id: string) => {
    host.stoppedRuns.push(id);
  }),
}));
vi.mock("./cursor_agent", () => ({
  cursorAgent: () => ({ id: "ada", engine: "claude", voice: "qwen-ryan" }),
}));
vi.mock("@/features/agents/personal/agent_voice", () => ({ agentVoice: () => "qwen-ryan" }));

import { CompanionConversation } from "./companion_conversation";

const options = (overrides: Record<string, unknown> = {}) => {
  const seen = {
    transcripts: [] as [string, string][],
    done: [] as Record<string, unknown>[],
    errors: [] as Error[],
    presented: [] as [string, string][],
    drawn: 0,
    drawingRead: 0,
    nothing: 0,
    answered: [] as Record<string, unknown>[],
    playing: 0,
    muted: 0,
    chats: 0,
    tools: [] as Record<string, unknown>[],
  };
  const value = {
    conversation: async () => "conv-1",
    assertCurrent: () => undefined,
    onPlaying: () => seen.playing++,
    onDone: (turn: Record<string, unknown>) => seen.done.push(turn),
    onTranscript: (id: string, text: string) => seen.transcripts.push([id, text]),
    onError: (error: Error) => seen.errors.push(error),
    onExpired: () => undefined,
    context: () => ({ history: "earlier: hi", task: "Writing the report", agents: ["Ada"] }),
    taskResult: () => "The report is ready. It has **three** parts.",
    screens: async () => [],
    companionMode: () => "team" as const,
    present: (reply: string, runId: string) => seen.presented.push([reply, runId]),
    drawing: () => seen.drawn++,
    drawingRead: () => seen.drawingRead++,
    onNothingHeard: () => seen.nothing++,
    onAnswered: (turn: Record<string, unknown>) => seen.answered.push(turn),
    onMuted: () => seen.muted++,
    openChat: () => seen.chats++,
    tool: async (tool: Record<string, unknown>) => {
      seen.tools.push(tool);
      return undefined;
    },
    ...overrides,
  };
  return { value, seen };
};

const pcm = btoa(String.fromCharCode(...new Array(12).fill(1)));

beforeEach(() => {
  host.hearing = [];
  host.hearFails = undefined;
  host.readings = [];
  host.runs = [];
  host.finishRun = [];
  host.warmed = [];
  host.stoppedRuns = [];
  host.said = [];
  host.stopSaying = 0;
  host.copied = [];
  host.muted = false;
});

describe("CompanionConversation", () => {
  it("answers a typed question on the cursor's agent and reads the reply aloud", async () => {
    const { value, seen } = options();
    const conversation = new CompanionConversation(value as never);
    await conversation.submitText("What is on my screen?");
    expect(seen.transcripts[0]![1]).toBe("What is on my screen?");
    await vi.waitFor(() => expect(host.runs).toHaveLength(1));
    expect(host.warmed[0]).toMatchObject({
      agent: { id: "ada", engine: "claude" },
      conversationId: "conv-1",
      companion: { companionMode: "team", displayCaptures: [] },
    });
    expect(host.warmed[0]!.key).toMatch(/^voice-warm:tutor:conv-1:/);
    const run = host.runs[0]!;
    expect(run.session).toBe(host.warmed[0]!.session);
    expect(run.prompt).toContain("earlier: hi");
    expect(run.prompt).toContain("A task is running for them now: Writing the report.");
    expect(run.prompt).toContain("They said: What is on my screen?");
    run.onText?.("It is a chart.");
    host.finishRun[0]!({ runId: "run-1", text: "It is a chart. Want more? [CHAT]" });
    await vi.waitFor(() => expect(seen.done).toHaveLength(1));
    expect(seen.done[0]).toMatchObject({
      prompt: "What is on my screen?",
      reply: "It is a chart. Want more?",
      interrupted: false,
    });
    expect(host.readings[0]!.voice).toBe("qwen-ryan");
    expect(host.readings[0]!.added.join(" ")).toBe("It is a chart. Want more?");
    expect(host.readings[0]!.ended).toBe(true);
    expect(seen.chats).toBe(1);
    expect(seen.presented).toEqual([["It is a chart. Want more? [CHAT]", "run-1"]]);
    expect(seen.answered).toEqual([
      { prompt: "What is on my screen?", reply: "It is a chart. Want more? [CHAT]", trail: false },
    ]);
    expect(seen.playing).toBeGreaterThan(0);
    expect(seen.errors).toEqual([]);
  });

  it("carries on the same engine session without repeating the history", async () => {
    const { value, seen } = options();
    const conversation = new CompanionConversation(value as never);
    await conversation.submitText("First");
    await vi.waitFor(() => expect(host.runs).toHaveLength(1));
    host.finishRun[0]!({ runId: "run-1", text: "One." });
    await vi.waitFor(() => expect(seen.done).toHaveLength(1));
    await conversation.submitText("Second");
    await vi.waitFor(() => expect(host.runs).toHaveLength(2));
    expect(host.runs[1]!.session).toBe(host.runs[0]!.session);
    expect(host.runs[1]!.prompt).not.toContain("earlier: hi");
    expect(host.warmed).toHaveLength(1);
  });

  it("hears what was said into the microphone and answers it", async () => {
    const { value, seen } = options();
    const conversation = new CompanionConversation(value as never);
    conversation.begin();
    await vi.waitFor(() => expect(host.hearing).toHaveLength(1));
    conversation.append(0, pcm);
    conversation.append(1, pcm);
    await vi.waitFor(() => expect(host.hearing[0]!.pushed).toHaveLength(2));
    host.hearing[0]!.emit({ kind: "heard", text: " open   the " });
    host.hearing[0]!.emit({ kind: "heard", text: "  " });
    host.hearing[0]!.emit({ kind: "heard", text: "report" });
    const done = conversation.commit();
    await vi.waitFor(() => expect(host.runs).toHaveLength(1));
    expect(host.hearing[0]!.stopped).toBe(1);
    expect(seen.transcripts[0]![1]).toBe("open the report");
    host.finishRun[0]!({ runId: "run-1", text: "Opening it." });
    await done;
    expect(seen.done[0]).toMatchObject({ prompt: "open the report", reply: "Opening it." });
  });

  it("says nothing was heard when the turn holds no words", async () => {
    const { value, seen } = options();
    const conversation = new CompanionConversation(value as never);
    conversation.begin();
    await vi.waitFor(() => expect(host.hearing).toHaveLength(1));
    await conversation.commit();
    expect(seen.nothing).toBe(1);
    expect(seen.done[0]).toMatchObject({ prompt: "", reply: "" });
    expect(host.runs).toHaveLength(0);
  });

  it("fails when hearing failed and nothing was heard", async () => {
    const { value, seen } = options();
    const conversation = new CompanionConversation(value as never);
    conversation.begin();
    await vi.waitFor(() => expect(host.hearing).toHaveLength(1));
    host.hearing[0]!.emit({ kind: "failed", error: "Microphone busy" });
    void conversation.commit().catch(() => undefined);
    await vi.waitFor(() => expect(seen.errors.map((e) => e.message)).toEqual(["Microphone busy"]));
  });

  it("refuses a second submit of the same turn", async () => {
    const { value } = options();
    const conversation = new CompanionConversation(value as never);
    conversation.begin();
    await vi.waitFor(() => expect(host.hearing).toHaveLength(1));
    void conversation.commit("hello").catch(() => undefined);
    await expect(conversation.commit("again")).rejects.toThrow(
      "Voice turn canceled or already submitted.",
    );
  });

  it("closes the session when audio arrives out of order", async () => {
    const { value, seen } = options();
    const conversation = new CompanionConversation(value as never);
    conversation.begin();
    await vi.waitFor(() => expect(host.hearing).toHaveLength(1));
    conversation.append(3, pcm);
    expect(seen.errors.map((e) => e.message)).toEqual(["Voice audio arrived out of order."]);
    conversation.append(0, pcm);
    expect(seen.errors).toHaveLength(1);
    await expect(conversation.commit("x")).rejects.toThrow("Voice session closed.");
  });

  it("closes the session when a recording runs too long", async () => {
    const { value, seen } = options();
    const conversation = new CompanionConversation(value as never);
    conversation.begin();
    const long = btoa("\u0001".repeat(24000 * 2 * 60 + 2));
    conversation.append(0, long);
    expect(seen.errors.map((e) => e.message)).toEqual(["Voice recording is too long."]);
  });

  it("reports an engine failure and ends the reading", async () => {
    const { value, seen } = options();
    const conversation = new CompanionConversation(value as never);
    await conversation.submitText("Do it");
    await vi.waitFor(() => expect(host.runs).toHaveLength(1));
    host.finishRun[0]!({ runId: "run-1", text: "", error: "Engine is signed out" });
    await vi.waitFor(() =>
      expect(seen.errors.map((e) => e.message)).toEqual(["Engine is signed out"]),
    );
    expect(host.readings[0]!.ended).toBe(true);
  });

  it("explains a reply the engine's safety filter turned down", async () => {
    const { value, seen } = options();
    const conversation = new CompanionConversation(value as never);
    await conversation.submitText("Something");
    await vi.waitFor(() => expect(host.runs).toHaveLength(1));
    host.finishRun[0]!({ runId: "run-1", text: "", error: "Blocked by content filter" });
    await vi.waitFor(() => expect(seen.done).toHaveLength(1));
    expect(seen.done[0]!.reply).toMatch(/safety filter turned that one down/);
    expect(seen.errors).toEqual([]);
  });

  it("hands work to an agent from a task tag and copies the answer while muted", async () => {
    host.muted = true;
    const { value, seen } = options();
    const conversation = new CompanionConversation(value as never);
    await conversation.submitText("Have Ada write it");
    await vi.waitFor(() => expect(host.runs).toHaveLength(1));
    host.finishRun[0]!({ runId: "run-1", text: "Ada is on it. [TASK @Ada: write the report]" });
    await vi.waitFor(() => expect(seen.done).toHaveLength(1));
    expect(seen.tools[0]).toMatchObject({
      name: "start_task",
      instruction: "write the report",
      agent: "Ada",
    });
    expect(host.copied).toEqual(["Ada is on it."]);
    expect(seen.muted).toBe(1);
  });

  it("draws a sketch the reply carries and says when it has been read", async () => {
    const { value, seen } = options();
    const conversation = new CompanionConversation(value as never);
    await conversation.submitText("Draw it");
    await vi.waitFor(() => expect(host.runs).toHaveLength(1));
    const sketch = 'Here.\n```misty-sketch\n{"elements":[]}\n```';
    host.runs[0]!.onText?.(sketch);
    host.finishRun[0]!({ runId: "run-1", text: sketch });
    await vi.waitFor(() => expect(seen.done).toHaveLength(1));
    expect(seen.drawn).toBeGreaterThan(0);
    expect(seen.drawingRead).toBe(1);
  });

  it("stops the run and the voice when interrupted", async () => {
    const { value, seen } = options();
    const conversation = new CompanionConversation(value as never);
    await conversation.submitText("Long one");
    await vi.waitFor(() => expect(host.runs).toHaveLength(1));
    await conversation.interrupt();
    expect(host.stoppedRuns).toEqual(["run-1"]);
    expect(host.stopSaying).toBe(1);
    host.finishRun[0]!({ runId: "run-1", text: "Too late." });
    await Promise.resolve();
    expect(seen.done).toHaveLength(0);
    await conversation.interrupt();
    expect(host.stopSaying).toBe(1);
  });

  it("reads a finished task's result aloud in the given voice", async () => {
    const { value, seen } = options();
    const conversation = new CompanionConversation(value as never);
    await conversation.readResult("inv-9", "qwen-serena");
    expect(host.said[0]![1]).toBe("qwen-serena");
    expect(host.said[0]![0]).toContain("The report is ready.");
    expect(seen.done[0]).toMatchObject({ id: "inv-9", prompt: "", reply: "" });
  });

  it("stops everything when closed", async () => {
    const { value, seen } = options();
    const conversation = new CompanionConversation(value as never);
    await conversation.submitText("Hi");
    await vi.waitFor(() => expect(host.runs).toHaveLength(1));
    conversation.close();
    conversation.close();
    expect(host.stoppedRuns).toEqual(["run-1"]);
    expect(host.stopSaying).toBe(1);
    expect(seen.errors).toEqual([]);
  });

  it("fails when the conversation can't be opened", async () => {
    const { value, seen } = options({
      conversation: async () => {
        throw "offline";
      },
    });
    new CompanionConversation(value as never);
    await vi.waitFor(() => expect(seen.errors.map((e) => e.message)).toEqual(["offline"]));
  });

  it("fails when hearing can't start", async () => {
    host.hearFails = new Error("No microphone");
    const { value, seen } = options();
    const conversation = new CompanionConversation(value as never);
    conversation.begin();
    void conversation.commit().catch(() => undefined);
    await vi.waitFor(() => expect(seen.errors.map((e) => e.message)).toEqual(["No microphone"]));
  });
});
