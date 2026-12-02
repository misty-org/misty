import { beforeEach, expect, it, vi } from "vitest";
import type * as RunContextsModule from "./run_contexts";

const run = vi.hoisted(() => ({
  created: [] as Record<string, unknown>[],
  follow: vi.fn(),
  canceled: [] as string[],
  followers: new Map<string, (event: { type: string }) => void>(),
  settle: vi.fn(),
  tabs: vi.fn(),
}));

vi.mock("@tauri-apps/api/core", async () => {
  const { fakeInvoke } = await import("./run-state/fake_misty_db.test_support");
  return {
    invoke: async (command: string, args: Record<string, string | null>) => {
      if (command === "agent_run_cancel") {
        run.canceled.push(String(args.runId));
        return undefined;
      }
      return fakeInvoke(command, args);
    },
  };
});
vi.mock("@/shared/platform/tauri", () => import("@/tests/mocks/tauri_host"));
vi.mock("@/features/agents/runs/invocations/api", () => ({
  aiSurfaceAPI: {
    createInvocation: async (input: Record<string, unknown>) => {
      run.created.push(input);
      return { invocationId: `child-${run.created.length}` };
    },
  },
}));
vi.mock("@/features/agents/runs/invocations/invocation_subscription", () => ({
  readRunFollow: run.follow,
}));
vi.mock("@/features/agents/runs/local-run/local_run_events", () => ({
  followLocalRunEvents: (runId: string, listener: (event: { type: string }) => void) => {
    run.followers.set(runId, listener);
    return () => run.followers.delete(runId);
  },
  publishLocalRunEvent: () => undefined,
}));
vi.mock("./device_job", () => ({
  buildDeviceJob: (input: unknown) => input,
  settleDeviceJob: run.settle,
  deviceJobMs: 1000,
}));
vi.mock("./run_contexts", async (load) => ({
  ...(await load<typeof RunContextsModule>()),
  openedTabs: run.tabs,
}));

import { cancelSubAgentsOf, delegationTools } from "./delegation_runs";
import { childrenOf, saveChildren } from "./delegation_tools";
import { rememberRun } from "./run_contexts";
import type { AiInvocationRequest } from "@/features/agents/runs/invocations/invocation_types";

const call = (
  name: string,
  input: Record<string, unknown>,
  { callId = "call", runId = "parent", signal = new AbortController().signal } = {},
) => delegationTools[name]!({ runId, callId, name, input, signal });

const tabScope = {
  deviceId: "device-1",
  kind: "browser_tab" as const,
  opaqueRef: "scope-ref",
  capabilities: ["browser.spawn_tabs"],
  metadata: { task_id: "task-9" },
};

beforeEach(async () => {
  const { rows, settings } = await import("./run-state/fake_misty_db.test_support");
  rows.clear();
  settings.clear();
  run.created.length = 0;
  run.canceled.length = 0;
  run.followers.clear();
  run.follow.mockReset();
  run.settle.mockReset();
  run.tabs.mockReset();
  await rememberRun("parent", "chat", { agentId: "agent" } as AiInvocationRequest, [tabScope], {
    account: "me",
  });
});

it("opens a browser tab for each sub-agent and hands each its own", async () => {
  run.settle.mockResolvedValue({ ok: true, output: { tabs: ["t1", "t2"] } });
  run.tabs.mockReturnValue([{ opaqueRef: "tab-1" }, { opaqueRef: "tab-2" }]);
  run.follow.mockResolvedValue({ state: "completed", events: [] });
  await call("agent.delegate", { tasks: [{ goal: "Look up one" }, { goal: "Look up two" }] });
  expect(run.settle.mock.calls[0]![0]).toMatchObject({
    operation: "browser.spawn_tabs",
    config: { agentId: "agent", taskId: "task-9" },
    input: { count: 2, scopeId: "scope-ref" },
  });
  expect(run.created.map((item) => item.deviceContexts)).toEqual([
    [{ opaqueRef: "tab-1" }],
    [{ opaqueRef: "tab-2" }],
  ]);
});

it("says so when the tabs couldn't be opened", async () => {
  run.settle.mockResolvedValue({ ok: false });
  await expect(call("agent.delegate", { tasks: [{ goal: "Look" }] })).rejects.toThrow(
    "could not open browser tabs",
  );
  expect(run.created).toHaveLength(0);
});

it("runs without tabs when this run has no browser to open them in", async () => {
  await rememberRun("solo", "chat", { agentId: "agent" } as AiInvocationRequest, [], {
    account: "me",
  });
  run.follow.mockResolvedValue({ state: "completed", events: [] });
  await call("agent.delegate", { tasks: [{ goal: "Look" }] }, { runId: "solo" });
  expect(run.settle).not.toHaveBeenCalled();
  expect(run.created[0]).toMatchObject({ deviceContexts: [] });
});

it("refuses an unknown run and a call with no id", async () => {
  await expect(
    call("agent.delegate", { tasks: [{ goal: "a" }] }, { runId: "ghost" }),
  ).rejects.toThrow("no record of what this run may use");
  await expect(
    call("agent.delegate", { tasks: [{ goal: "a" }], browser: false }, { callId: "  " }),
  ).rejects.toThrow("The tool arguments are invalid.");
});

it("waits for a child to finish, then reports its answer or its error", async () => {
  let state = "running";
  run.follow.mockImplementation(async (runId: string) =>
    runId === "child-1"
      ? {
          state,
          events:
            state === "running"
              ? []
              : [
                  { type: "assistant.message", text: "not json" },
                  { type: "invocation.failed", error: "Blocked" },
                ],
        }
      : null,
  );
  const first = new AbortController();
  const pending = call(
    "agent.delegate",
    {
      tasks: [{ goal: "Find", output_schema: { type: "object" } }, { goal: "Other" }],
      browser: false,
    },
    { signal: first.signal },
  );
  await vi.waitFor(() => expect(run.followers.has("child-1")).toBe(true));
  state = "failed";
  run.followers.get("child-2")?.({ type: "message.delta" });
  run.followers.get("child-1")!({ type: "invocation.failed" });
  await vi.waitFor(() => expect(run.followers.has("child-1")).toBe(false));
  const controller = new AbortController();
  controller.abort();
  const result = (await call("agent.wait", {}, { signal: controller.signal })) as {
    subagents: Record<string, unknown>[];
    still_running: number;
    next?: string;
  };
  expect(result.subagents[0]).toMatchObject({
    state: "failed",
    answer: "not json",
    error: "Blocked",
  });
  expect(result.still_running).toBe(1);
  expect(result.next).toContain("agent_wait");
  first.abort();
  expect(await pending).toMatchObject({ still_running: 1 });
});

it("stops a run's unfinished sub-agents, and nothing for a run it doesn't know", async () => {
  await saveChildren("me", "parent", [
    { callId: "c", taskIndex: 0, goal: "a", runId: "r1", state: "running", answer: "", error: "" },
    {
      callId: "c",
      taskIndex: 1,
      goal: "b",
      runId: "r2",
      state: "completed",
      answer: "",
      error: "",
    },
  ]);
  await cancelSubAgentsOf("parent");
  expect(run.canceled).toEqual(["r1"]);
  await cancelSubAgentsOf("ghost");
  expect(run.canceled).toEqual(["r1"]);
  expect(await childrenOf("me", "parent")).toHaveLength(2);
});
