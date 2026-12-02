import { beforeEach, describe, expect, it, vi } from "vitest";

type Handlers = {
  onEvent: (event: Record<string, unknown> & { type: string }) => void;
  onError: (error: Error) => void;
};

const host = vi.hoisted(() => ({
  created: [] as Record<string, unknown>[],
  warmed: [] as Record<string, unknown>[],
  canceled: [] as string[],
  handlers: undefined as Handlers | undefined,
  stopped: 0,
  engines: [] as { id: string }[] | Error,
  defaultId: "claude" as string | undefined,
  listCalls: 0,
}));

vi.mock("@/features/agents/runs/invocations/api", () => ({
  aiSurfaceAPI: {
    createInvocation: vi.fn(async (request: Record<string, unknown>) => {
      host.created.push(request);
      return { invocationId: "run-1" };
    }),
    cancelInvocation: vi.fn(async (id: string) => {
      host.canceled.push(id);
    }),
  },
  subscribeToAiInvocation: vi.fn((_address: string, handlers: Handlers) => {
    host.handlers = handlers;
    return () => {
      host.stopped++;
    };
  }),
}));
vi.mock("@/features/agents/runs/local-run/start_run", () => ({
  warmLocalRun: vi.fn(async (request: Record<string, unknown>) => {
    host.warmed.push(request);
  }),
}));
vi.mock("@/features/agents/runs/local-run/local_run_parts", () => ({
  followAddress: (id: string) => `follow:${id}`,
}));
vi.mock("@/features/agents/personal/agent_account", () => ({ agentAccountId: () => "acct" }));
vi.mock("@/features/agents/personal/device_grants", () => ({
  desktopDeviceGrants: vi.fn(async () => {
    throw new Error("no grants");
  }),
}));
vi.mock("./engines_api", () => ({
  mistyEngine: "misty",
  listEngines: vi.fn(async () => {
    host.listCalls++;
    if (host.engines instanceof Error) throw host.engines;
    return host.engines;
  }),
}));
vi.mock("./default_engine", () => ({
  resolveDefaultEngine: () => ({ engine: host.defaultId ? { id: host.defaultId } : undefined }),
  defaultEngineAgent: (id: string) => `agent-of-${id}`,
}));

const load = async () => {
  vi.resetModules();
  return import("./engine_run");
};

beforeEach(() => {
  host.created = [];
  host.warmed = [];
  host.canceled = [];
  host.handlers = undefined;
  host.stopped = 0;
  host.engines = [{ id: "claude" }];
  host.defaultId = "claude";
  host.listCalls = 0;
});

describe("runOnEngine", () => {
  it("starts a quick run on the default engine and streams its text until it completes", async () => {
    const { runOnEngine } = await load();
    const texts: string[] = [];
    const started: string[] = [];
    const result = runOnEngine({
      prompt: "Summarize",
      key: "page:read/1",
      onText: (text) => texts.push(text),
      onStarted: (id) => started.push(id),
    });
    await vi.waitFor(() => expect(host.handlers).toBeDefined());
    host.handlers!.onEvent({ type: "response.delta", delta: "Hel" });
    host.handlers!.onEvent({ type: "response.delta", delta: "lo" });
    host.handlers!.onEvent({ type: "assistant.message", text: "Hello there" });
    host.handlers!.onEvent({ type: "invocation.completed" });
    host.handlers!.onEvent({ type: "invocation.failed", error: "late" });
    await expect(result).resolves.toEqual({ runId: "run-1", text: "Hello there" });
    expect(started).toEqual(["run-1"]);
    expect(texts).toEqual(["Hel", "Hello", "Hello there"]);
    expect(host.stopped).toBe(1);
    const request = host.created[0]!;
    expect(request).toMatchObject({
      mode: "quick",
      prompt: "Summarize",
      engineId: "claude",
      agentId: "agent-of-claude",
      conversationId: "misty_page_read_1",
      deviceContexts: [],
      idempotencyKey: "misty:page:read/1:acct",
    });
    expect(request.cursor).toBeUndefined();
  });

  it("uses the agent's own engine, its conversation and companion details", async () => {
    const { runOnEngine } = await load();
    const result = runOnEngine({
      prompt: "Hi",
      key: "k",
      agent: { id: "ada", engine: "codex" },
      conversationId: "conv-9",
      companion: { companionMode: "team", displayCaptures: [] },
      history: [{ prompt: "a", reply: "b", at: "2026-01-01" }],
    });
    await vi.waitFor(() => expect(host.handlers).toBeDefined());
    host.handlers!.onEvent({ type: "invocation.canceled" });
    await expect(result).resolves.toEqual({ runId: "run-1", text: "", error: "Stopped." });
    expect(host.created[0]).toMatchObject({
      mode: "companion",
      engineId: "codex",
      agentId: "ada",
      conversationId: "conv-9",
      cursor: true,
      companionMode: "team",
      historyTurns: [{ prompt: "a", reply: "b", created_at: "2026-01-01" }],
    });
    expect(host.listCalls).toBe(0);
  });

  it("asks for the default engine when the agent runs on Misty", async () => {
    const { runOnEngine } = await load();
    void runOnEngine({
      prompt: "x",
      key: "k",
      agent: { id: "m", engine: "misty" },
      session: "s:1",
    });
    await vi.waitFor(() => expect(host.created).toHaveLength(1));
    expect(host.created[0]).toMatchObject({ engineId: "claude", conversationId: "misty_s_1" });
  });

  it("refuses to run with no default engine", async () => {
    host.defaultId = undefined;
    const { runOnEngine, noDefaultEngine } = await load();
    await expect(runOnEngine({ prompt: "x", key: "k" })).rejects.toThrow(noDefaultEngine);
  });

  it("lists the engines again after a failed listing", async () => {
    host.engines = new Error("offline");
    const { defaultEngineId } = await load();
    await expect(defaultEngineId()).rejects.toThrow("offline");
    host.engines = [{ id: "claude" }];
    await expect(defaultEngineId()).resolves.toBe("claude");
    await expect(defaultEngineId()).resolves.toBe("claude");
    expect(host.listCalls).toBe(2);
  });
});

describe("followEngineRun", () => {
  it("reports a failed run with its error and the text so far", async () => {
    const { followEngineRun } = await load();
    const result = followEngineRun("r2");
    host.handlers!.onEvent({ type: "response.delta", delta: "part" });
    host.handlers!.onEvent({ type: "invocation.failed", error: "Engine crashed" });
    await expect(result).resolves.toEqual({ runId: "r2", text: "part", error: "Engine crashed" });
  });

  it("reports a subscription error", async () => {
    const { followEngineRun } = await load();
    const result = followEngineRun("r3");
    host.handlers!.onError(new Error("socket closed"));
    await expect(result).resolves.toEqual({ runId: "r3", text: "", error: "socket closed" });
  });

  it("stops the run when its signal aborts", async () => {
    const { followEngineRun } = await load();
    const controller = new AbortController();
    const result = followEngineRun("r4", { signal: controller.signal });
    controller.abort();
    await expect(result).resolves.toEqual({ runId: "r4", text: "", error: "Stopped." });
    expect(host.canceled).toEqual(["r4"]);
  });
});

describe("warmEngine and stopEngineRun", () => {
  it("warms a local run with an empty prompt", async () => {
    const { warmEngine } = await load();
    await warmEngine({ key: "warm", session: "tutor:1" });
    expect(host.warmed[0]).toMatchObject({
      prompt: "",
      engineId: "claude",
      conversationId: "misty_tutor_1",
    });
  });

  it("cancels a run by its id", async () => {
    const { stopEngineRun } = await load();
    await stopEngineRun("r5");
    expect(host.canceled).toEqual(["r5"]);
  });
});
