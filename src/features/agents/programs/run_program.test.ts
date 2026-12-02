import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(async () => undefined),
  start: vi.fn(),
  sessions: [] as Array<{ conversationId: string; agentId: string; taskId: string }>,
  tabs: [] as Array<{ scopeId: string; url: string; title: string }>,
  sandbox: vi.fn(),
  host: vi.fn(),
}));

vi.mock("@/native/invoke", () => ({ invoke: mocks.invoke }));
vi.mock("@/features/agents/runs/hosted-sessions/hosted_sessions", () => ({
  startHostedSession: mocks.start,
}));
vi.mock("@/features/agents/runs/hosted-sessions/hosted_sessions_state", () => ({
  sessions: () => mocks.sessions,
}));
vi.mock("@/features/agents/tabs/agent_tabs", () => ({
  agentTabsForTask: (taskId: string) => (taskId === "task-1" ? mocks.tabs : []),
}));
vi.mock("./page_host", () => ({ pageHost: (state: unknown) => mocks.host(state) }));
vi.mock("./prelude", () => ({ programPrelude: "prelude" }));
vi.mock("./sandbox", () => ({ runInSandbox: mocks.sandbox }));

const { DeviceOperationNotAttempted } =
  await import("@/features/agents/runs/jobs/worker_browser_jobs");
const { runProgram } = await import("./run_program");
type Job = Parameters<typeof runProgram>[0];

const job = (over: Partial<Job> = {}): Job =>
  ({
    id: "job-1",
    scopeId: "scope-1",
    operation: "browser.run",
    input: { code: "return 1", conversationId: "c1" },
    config: { agentId: "a1", policyCall: "call-7" },
    deadlineAt: new Date(Date.now() + 600_000).toISOString(),
    ...over,
  }) as Job;

type State = {
  taskId: () => string;
  openTab: (url: string) => Promise<string>;
  notes: unknown[];
  kept: Set<string>;
  calls: number;
};

beforeEach(() => {
  mocks.sessions = [{ conversationId: "c1", agentId: "a1", taskId: "task-1" }];
  mocks.tabs = [{ scopeId: "t1", url: "https://a.test/", title: "A" }];
  mocks.invoke.mockClear();
  mocks.start.mockReset().mockResolvedValue({ tabs: [{ opaque_ref: "tab-9" }] });
  mocks.host.mockReset().mockReturnValue(async () => null);
  mocks.sandbox.mockReset().mockResolvedValue({ ok: true, value: { found: 3 }, logs: ["hi"] });
});

describe("runProgram", () => {
  it("runs the code against the page host and reports what it found", async () => {
    const result = await runProgram(job(), new AbortController().signal, () => "lease");
    expect(mocks.sandbox).toHaveBeenCalledWith("prelude", "return 1", expect.any(Function), {
      deadline: expect.any(Number),
    });
    expect(result).toMatchObject({
      ok: true,
      value: { found: 3 },
      logs: ["hi"],
      notes: [],
      kept: [],
      tabs: [{ id: "t1", url: "https://a.test/", title: "A" }],
      pageCalls: 0,
      opened: [],
    });
    const state = mocks.host.mock.calls[0]![0] as State;
    expect(state.taskId()).toBe("task-1");
  });

  it("opens tabs through the policy check and the hosted session, keeping each once", async () => {
    await runProgram(job(), new AbortController().signal, () => "lease");
    const state = mocks.host.mock.calls[0]![0] as State;
    await expect(state.openTab("https://b.test/")).resolves.toBe("tab-9");
    await state.openTab("https://b.test/again");
    expect(mocks.invoke).toHaveBeenCalledWith("agent_program_opens", {
      policyCall: "call-7",
      url: "https://b.test/",
    });
    expect(mocks.start.mock.calls[0]![0]).toMatchObject({
      id: "job-1.open.1",
      operation: "browser.session",
      input: { scopeId: "scope-1", url: "https://b.test/", newTab: true, conversationId: "c1" },
    });
    mocks.start.mockResolvedValueOnce({ tabs: [] });
    await expect(state.openTab("https://c.test/")).rejects.toThrow(
      "The browser did not open a tab.",
    );
  });

  it("returns the program's failure", async () => {
    mocks.sandbox.mockResolvedValue({ ok: false, error: "boom at line 1", logs: [] });
    const result = await runProgram(job(), new AbortController().signal, () => null);
    expect(result).toMatchObject({ ok: false, error: "boom at line 1" });
    expect(result).not.toHaveProperty("value");
  });

  it("cuts a value too big to return, allowing more when it is saved", async () => {
    const big = "x".repeat(30_000);
    mocks.sandbox.mockResolvedValue({ ok: true, value: big, logs: [] });
    const cut = await runProgram(job(), new AbortController().signal, () => null);
    expect(String(cut.value)).toMatch(/… \(cut: return less, or note\(\) rows\)$/);
    const saved = await runProgram(
      job({ input: { code: "return 1", conversationId: "c1", saveAs: "rows.json" } }),
      new AbortController().signal,
      () => null,
    );
    expect(saved.value).toBe(big);
  });

  it("knows no task for a run with no matching session", async () => {
    mocks.sessions = [{ conversationId: "c1", agentId: "other", taskId: "task-1" }];
    const result = await runProgram(job(), new AbortController().signal, () => null);
    expect(result.tabs).toEqual([]);
  });

  it("refuses code that is empty or too long, and a job past its deadline", async () => {
    await expect(
      runProgram(job({ input: { code: "  " } }), new AbortController().signal, () => null),
    ).rejects.toBeInstanceOf(DeviceOperationNotAttempted);
    await expect(
      runProgram(
        job({ input: { code: "x".repeat(20_001) } }),
        new AbortController().signal,
        () => null,
      ),
    ).rejects.toThrow("invalid_program");
    await expect(
      runProgram(
        job({ deadlineAt: new Date(Date.now() + 5_000).toISOString() }),
        new AbortController().signal,
        () => null,
      ),
    ).rejects.toThrow("device_execution_expired");
    await expect(
      runProgram(job({ deadlineAt: undefined }), new AbortController().signal, () => null),
    ).rejects.toThrow("device_execution_expired");
    expect(mocks.sandbox).not.toHaveBeenCalled();
  });
});
