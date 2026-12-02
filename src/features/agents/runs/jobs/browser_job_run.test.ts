import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  invoked: [] as [string, Record<string, unknown>][],
  outputs: [] as (Record<string, unknown> | Error)[],
  logged: [] as [unknown, Record<string, unknown>][],
  tab: undefined as { url?: string } | undefined,
  awake: true,
  notes: [] as [string, string, boolean][],
  touched: 0,
  pictured: [] as string[],
  registerFails: undefined as Error | undefined,
  runtimeId: "runtime-1" as string | null,
  extracted: [] as Record<string, unknown>[],
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(async (command: string, args: Record<string, unknown>) => {
    host.invoked.push([command, args]);
    if (command !== "browser_agent_execute_bounded") return undefined;
    const next = host.outputs.shift() ?? {};
    if (next instanceof Error) throw next;
    return next;
  }),
}));
vi.mock("@/features/agents/browser-log/record_browser_log", () => ({
  recordBrowserLog: (job: unknown, result: Record<string, unknown>) =>
    host.logged.push([job, result]),
}));
vi.mock("@/features/agents/engines/misty_calls", () => ({
  extractOnEngine: vi.fn(async (input: Record<string, unknown>) => {
    host.extracted.push(input);
    return { data: { price: 9 } };
  }),
}));
vi.mock("@/features/agents/tabs/agent_tab_pictures", () => ({
  pictureAgentTab: async (scope: string) => {
    host.pictured.push(scope);
  },
}));
vi.mock("@/features/agents/tabs/agent_tabs", () => ({
  agentTab: () => host.tab,
  wakeAgentTab: async () => host.awake,
  noteAgentTabJob: (scope: string, run: string, busy: boolean) =>
    host.notes.push([scope, run, busy]),
}));
vi.mock("@/features/agents/runs/hosted-sessions/hosted_sessions_state", () => ({
  touchHostedSession: () => {
    host.touched++;
  },
}));
vi.mock("./worker_device_jobs", () => ({
  isBrowserSnapshotStale: (error: unknown) => String(error).includes("browser_snapshot_stale:"),
}));
vi.mock("./worker_browser_jobs", () => ({
  DeviceOperationNotAttempted: class extends Error {
    constructor(error: unknown) {
      super(error instanceof Error ? error.message : String(error));
      this.name = "DeviceOperationNotAttempted";
    }
  },
  browserRuntimeIdForScope: async () => host.runtimeId,
  registerRunBoundBrowserContext: async () => {
    if (host.registerFails) throw host.registerFails;
  },
  browserDeviceRequest: async (job: { operation: string; input?: unknown }) => ({
    op: job.operation,
    input: job.input,
  }),
  browserAgentExecutionRequest: () => ({ input: { __mistyTaskId: "task-1" } }),
}));

import { executeBrowserJob } from "./browser_job_run";

const job = (patch: Record<string, unknown> = {}) =>
  ({
    id: "job-1",
    runId: "run-1",
    scopeId: "scope-1",
    contextId: "ctx",
    deadlineAt: "later",
    operation: "browser.click",
    input: {},
    ...patch,
  }) as never;

const executions = () =>
  host.invoked.filter(([command]) => command === "browser_agent_execute_bounded");

beforeEach(() => {
  host.invoked = [];
  host.outputs = [];
  host.logged = [];
  host.tab = undefined;
  host.awake = true;
  host.notes = [];
  host.touched = 0;
  host.pictured = [];
  host.registerFails = undefined;
  host.runtimeId = "runtime-1";
  host.extracted = [];
});
afterEach(() => {
  vi.useRealTimers();
});

describe("executeBrowserJob", () => {
  it("runs the step in the agent's tab, logs it and gives the grant back", async () => {
    host.outputs = [{ ok: true }];
    const output = await executeBrowserJob(job(), new AbortController().signal, "lease");
    expect(output).toEqual({ ok: true });
    expect(executions()[0]![1]).toEqual({
      request: {
        control: {
          executionId: "job-1",
          deadlineAt: "later",
          leaseExpiresAt: "lease",
          scopeId: "scope-1",
          grantId: "ctx:job-1",
        },
        operation: { op: "browser.click", input: {} },
      },
    });
    expect(host.logged[0]![1]).toEqual({ output: { ok: true } });
    expect(host.notes).toEqual([
      ["scope-1", "run-1", true],
      ["scope-1", "run-1", false],
    ]);
    expect(host.pictured).toEqual(["scope-1"]);
    expect(host.invoked.at(-1)).toEqual([
      "browser_agent_grant_revoke",
      { request: { id: "runtime-1", grantId: "ctx:job-1" } },
    ]);
  });

  it("refuses to run in an agent tab that closed", async () => {
    host.tab = { url: "https://a.test" };
    host.awake = false;
    await expect(
      executeBrowserJob(job(), new AbortController().signal, null),
    ).rejects.toMatchObject({
      name: "DeviceOperationNotAttempted",
      message: "agent_tab_closed",
    });
    expect(host.logged[0]![1]).toHaveProperty("error");
  });

  it("says the step was never tried when its browser context can't be set up", async () => {
    host.registerFails = new Error("no context");
    host.runtimeId = null;
    await expect(
      executeBrowserJob(job(), new AbortController().signal, null),
    ).rejects.toMatchObject({
      name: "DeviceOperationNotAttempted",
    });
    expect(host.invoked.some(([command]) => command === "browser_agent_grant_revoke")).toBe(false);
  });

  it("treats a stale snapshot as a step never tried", async () => {
    host.outputs = [new Error("browser_snapshot_stale: page moved")];
    await expect(
      executeBrowserJob(job(), new AbortController().signal, null),
    ).rejects.toMatchObject({
      name: "DeviceOperationNotAttempted",
    });
  });

  it("reports a failed workspace step to autopilot", async () => {
    const heard: unknown[] = [];
    const listen = (event: Event) => heard.push((event as CustomEvent).detail);
    window.addEventListener("misty:autopilot-error", listen);
    host.outputs = [new Error("boom"), new Error("bang")];
    await expect(
      executeBrowserJob(
        job({ operation: "browser.workspace.visual" }),
        new AbortController().signal,
        null,
      ),
    ).rejects.toMatchObject({ name: "DeviceOperationNotAttempted" });
    await expect(
      executeBrowserJob(
        job({ operation: "browser.workspace.act" }),
        new AbortController().signal,
        null,
      ),
    ).rejects.toThrow("bang");
    window.removeEventListener("misty:autopilot-error", listen);
    expect(heard).toEqual([
      { taskId: "task-1", message: "Error: boom" },
      { taskId: "task-1", message: "Error: bang" },
    ]);
  });

  it("cancels the step when the job is aborted", async () => {
    const controller = new AbortController();
    host.outputs = [{ ok: true }];
    const running = executeBrowserJob(job(), controller.signal, null);
    controller.abort();
    await expect(running).rejects.toMatchObject({ name: "DeviceOperationNotAttempted" });
    expect(host.invoked.some(([command]) => command === "browser_agent_execution_cancel")).toBe(
      true,
    );
  });

  it("reads the page structurally with the default engine when asked to extract", async () => {
    host.outputs = [{ url: "https://shop.test", title: "Shop", markdown: "Price 9" }];
    const output = await executeBrowserJob(
      job({
        operation: "browser.extract",
        input: { instruction: "Find the price", schema: { type: "object" } },
      }),
      new AbortController().signal,
      null,
    );
    expect(output.data).toEqual({ price: 9 });
    expect(host.extracted[0]).toMatchObject({
      instruction: "Find the price",
      url: "https://shop.test",
      title: "Shop",
    });
    host.outputs = [{ url: 4 }];
    const plain = await executeBrowserJob(
      job({ operation: "browser.extract" }),
      new AbortController().signal,
      null,
    );
    expect(plain).toEqual({ url: 4 });
  });

  it("looks again, then reopens the page, when a snapshot comes back blank", async () => {
    vi.useFakeTimers();
    host.tab = { url: "https://site.test" };
    host.outputs = [
      { page: { url: "about:blank" } },
      { url: "" },
      {},
      { page: { url: "https://site.test" } },
    ];
    const running = executeBrowserJob(
      job({ operation: "browser.snapshot" }),
      new AbortController().signal,
      null,
    );
    await vi.advanceTimersByTimeAsync(1_500);
    expect(await running).toEqual({ page: { url: "https://site.test" } });
    expect(
      executions().map(([, args]) => (args.request as { operation: { op: string } }).operation.op),
    ).toEqual(["browser.snapshot", "browser.snapshot", "browser.navigate", "browser.snapshot"]);
  });

  it("keeps a snapshot that came back on the second look", async () => {
    vi.useFakeTimers();
    host.tab = { url: "https://site.test" };
    host.outputs = [{ url: "about:blank" }, { url: "https://site.test" }];
    const running = executeBrowserJob(
      job({ operation: "browser.find" }),
      new AbortController().signal,
      null,
    );
    await vi.advanceTimersByTimeAsync(1_500);
    expect(await running).toEqual({ url: "https://site.test" });
    expect(executions()).toHaveLength(2);
  });

  it("keeps a page that loaded the first time", async () => {
    host.tab = { url: "https://site.test" };
    host.outputs = [{ url: "https://site.test" }];
    await executeBrowserJob(
      job({ operation: "browser.snapshot" }),
      new AbortController().signal,
      null,
    );
    expect(executions()).toHaveLength(1);
  });
});
