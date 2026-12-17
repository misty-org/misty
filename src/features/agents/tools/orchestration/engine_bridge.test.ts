// Exercise the desktop dispatcher, real target resolution, deterministic IDs,
// local start and CLI request serialization. No vendor CLI or user data.
import { beforeEach, expect, it, vi } from "vitest";
import { startLocalRunWork } from "@/features/agents/tools";
import { answerFor } from "@/features/agents/tools/host";
import { rememberRun, loadRunEntry } from "@/features/agents/tools/run_contexts";
import { runIdFor } from "@/features/agents/runs/local-run/run_identity";
import { startLocalRun } from "@/features/agents/runs/local-run/start_run";
import { rows, settings } from "@/features/agents/tools/run-state/fake_misty_db.test_support";
import type { AiInvocationRequest } from "@/features/agents/runs/invocations/invocation_types";

const fixture = vi.hoisted(() => ({
  starts: new Map<string, Record<string, unknown>>(),
  active: new Set(["alpha"]),
  failAfterStart: false,
  launches: 0,
  followState: "running",
  changed: false,
  codex: true,
  checkout: true,
  topLevel: true,
  selector: true,
  rejectCheckout: false,
  device: "local-device",
  session: 1,
}));
vi.mock("@tauri-apps/api/core", async () => {
  const { fakeInvoke } =
    await import("@/features/agents/tools/run-state/fake_misty_db.test_support");
  return {
    invoke: async (command: string, args: Record<string, string | null>) => {
      if (command === "agent_run_start") {
        const { runId, body } = args as unknown as { runId: string; body: Record<string, unknown> };
        if (fixture.rejectCheckout) throw "worker_checkout_rejected";
        fixture.launches++;
        fixture.starts.set(runId, body);
        if (fixture.failAfterStart) throw new Error("Response lost");
        return;
      }
      if (command === "engine_channels_list")
        return [
          { engine: "claude", enabled: true },
          { engine: "codex", enabled: fixture.codex },
        ];
      if (command === "direct_apps_list") return [];
      if (command === "agents_device_snapshot")
        return { device: { id: fixture.device, status: "online" } };
      return fakeInvoke(command, args);
    },
  };
});
vi.mock("@/native/invoke", async () => ({ invoke: (await import("@tauri-apps/api/core")).invoke }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ label: "window-1" }) }));
vi.mock("@/api/client/session", async (actual) => ({
  ...(await actual<object>()),
  readAPIAccountId: () => "me",
  readAPISessionGeneration: () => fixture.session,
}));
vi.mock("@/features/agents/local_run", async () => ({
  rememberRun: (await import("@/features/agents/tools/run_contexts")).rememberRun,
  blankConversationState: () => ({}),
  readConversationState: async () => ({}),
  collaborationOf: () => ({ mode: "act" }),
  computerName: async () => "Mac",
}));
vi.mock("@/features/app-windows", () => ({
  currentProfile: () => ({ id: "local" }),
  spaceWindow: () => ({ spaceId: "alpha" }),
  spacesSnapshot: () => ({ spaces: [...fixture.active].map((id) => ({ id })) }),
}));
vi.mock("@/features/agents/personal/agent_account", () => ({
  agentAccountId: () => "me",
  isSignedIn: () => true,
}));
vi.mock("@/features/agents/engines/engines_api", () => ({
  mistyEngine: "misty",
  engineModels: async () => [{ id: "sonnet" }],
  usablePick: () => "sonnet",
  modelNamed: () => ({ id: "sonnet" }),
  listEngines: async () =>
    ["claude", "codex"].map((id) => ({
      id,
      installed: true,
      supportsMcp: true,
      supportsWorkerWorktrees: fixture.checkout,
      supportsTopLevelWorkerWorktrees: fixture.topLevel,
      supportsWorkerRepositorySelection: fixture.selector,
      modes: [{ id: id === "claude" ? "default" : "read-only", kind: "asks" }],
    })),
  listEngineModels: async (engine: string) => [
    { id: engine === "claude" ? "sonnet" : "gpt-5", efforts: [{ id: "high" }] },
  ],
}));
vi.mock("@/features/engine-config/channels", () => ({ OFFERED_ENGINES: ["claude", "codex"] }));
vi.mock("@/features/agents/runs/invocations/invocation_subscription", () => ({
  readRunFollow: async () => ({ state: fixture.followState, events: [] }),
}));
vi.mock("@/features/agents/runs/local-run/local_run_events", () => ({
  publishLocalRunEvent: vi.fn(),
  watchAllRunEvents: () => vi.fn(),
}));
vi.mock("@/features/agents/runs/local-run/local_run_parts", () => ({}));
vi.mock("@/features/agents/runs/local-run/artifacts", () => ({}));
vi.mock("@/features/agents/runs/local-run/resolved_context", () => ({
  resolveContext: async () => [],
}));
vi.mock("@/features/agents/runs/invocations/device_run_grants", () => ({
  withDeviceRunGrants: async () => [],
}));
vi.mock("@/features/agents/conversations/state/use_misty_store", () => ({
  useMistyStore: { getState: () => ({ conversations: [] }) },
}));
vi.mock("@/features/agents/conversations/composer/controls/engine_options", () => ({
  effectiveEffort: () => "",
}));
vi.mock("@/features/agents/conversations/composer/controls/composer_choices", () => ({
  choicesForTurn: async () => ({}),
  takeBrowserAttachment: () => undefined,
}));
vi.mock("@/features/computer-use/computer_use_attachment", () => ({
  takeComputerUseAttachment: () => undefined,
}));
vi.mock("@/features/agents/conversations/composer/local_attachments", () => ({
  localAttachmentsForRun: async () => [],
}));
vi.mock("@/features/agents/personal/personal_agents_store", () => ({
  personalAgentFor: async () => {
    if (fixture.changed) fixture.active.clear();
    return undefined;
  },
}));
vi.mock("@/features/agents/now/teammates", () => ({ teammateClaimsNote: () => "" }));
vi.mock("@/features/account/core", () => ({}));
vi.mock("@/features/agents/tools/device_job", () => ({}));
vi.mock("@/features/agents/tools/agent_tools", () => ({ agentTools: {} }));
vi.mock("@/features/agents/tools/apps_tools", () => ({ appsTools: {} }));
vi.mock("@/features/agents/tools/device_tools", () => ({ deviceTools: {} }));
vi.mock("@/features/agents/tools/run_state_tools", () => ({ runStateTools: {} }));
vi.mock("@/features/agents/tools/space_tools", () => ({ spaceTools: {} }));

const call = (action: string, args: Record<string, unknown>, run_id = "p") =>
  answerFor(
    {
      run_id,
      call_id: crypto.randomUUID(),
      name: "agent.orchestration",
      input: { action, ...args },
    },
    new AbortController().signal,
  );

beforeEach(async () => {
  rows.clear();
  settings.clear();
  fixture.starts.clear();
  fixture.launches = 0;
  fixture.followState = "running";
  fixture.active.add("alpha");
  fixture.failAfterStart = false;
  fixture.changed = false;
  fixture.codex = true;
  fixture.checkout = true;
  fixture.topLevel = true;
  fixture.selector = true;
  fixture.rejectCheckout = false;
  fixture.device = "local-device";
  fixture.session = 1;
  await rememberRun(
    "p",
    "conversation",
    {
      windowLabel: "chat",
      agentId: "ada",
      spaceId: "alpha",
      collaborationMode: "act",
      permissionMode: "supervised",
    } as AiInvocationRequest,
    [],
    { account: "me", engineId: "claude", modelId: "sonnet" },
  );
  return startLocalRunWork();
});

it("sends independent Claude and Codex requests with the same authority through the registered host", async () => {
  await call("run-create", { objective: "Release" });
  const results = await Promise.all([
    call("worker-start", { spec: "Build" }),
    call("worker-start", { spec: "Check", engine: "codex", model: "gpt-5", effort: "high" }),
  ]);
  for (const result of results)
    expect(result).toMatchObject({ state: "done", result: { dispatch: { status: "dispatched" } } });
  const requests = [...fixture.starts.values()];
  expect(requests).toHaveLength(2);
  expect(requests).toEqual(
    expect.arrayContaining([
      expect.objectContaining({
        engine: expect.objectContaining({ id: "claude", model: "sonnet", fresh: true }),
        engine_mode: "default",
      }),
      expect.objectContaining({
        engine: expect.objectContaining({
          id: "codex",
          model: "gpt-5",
          effort: "high",
          fresh: true,
        }),
        engine_mode: "read-only",
      }),
    ]),
  );
  for (const [id, body] of fixture.starts) {
    expect(body).toMatchObject({
      account: "me",
      parent_run_id: "p",
      delegated_from: "p",
      space_id: "alpha",
      conversation_id: "",
      trigger: "delegated",
      permission_mode: "supervised",
      collaboration_mode: "act",
      device_contexts: [],
    });
    expect(body.hosted).toBeUndefined();
    expect(body).not.toHaveProperty("worker_repo");
    expect(body).not.toHaveProperty("worker_base_branch");
    expect(await loadRunEntry(id)).toMatchObject({
      account: "me",
      agentId: "ada",
      spaceId: "alpha",
      parentRunId: "p",
    });
    expect(await call("send", { body: "Ready", to: "coordinator" }, id)).toMatchObject({
      state: "done",
    });
    expect(await call("worker-start", { spec: "More" }, id)).toMatchObject({ state: "failed" });
  }
  expect(await call("check", {})).toMatchObject({ state: "done", result: { count: 2 } });
});

it("reuses the native run identity when the start acknowledgment is lost", async () => {
  const args = { requestId: "dedupe", engine: "codex", spec: "Check the plan" };
  fixture.failAfterStart = true;
  expect(await call("worker-start", args)).toMatchObject({ state: "uncertain" });
  const [first] = fixture.starts.keys();
  fixture.failAfterStart = false;
  expect(await call("worker-start", args)).toMatchObject({
    state: "done",
    result: { dispatch: { workerId: first } },
  });
  expect([...fixture.starts.keys()]).toEqual([first]);
  expect(fixture.launches).toBe(1);
  expect(await runIdFor("me", String(fixture.starts.get(first!)?.idempotency_key))).toEqual(first);
});

const channelParent = (extra: Partial<AiInvocationRequest> = {}) =>
  startLocalRun({
    agentId: "ada",
    spaceId: "alpha",
    conversationId: "current-thread",
    channelId: "channel",
    idempotencyKey: "thread-turn:1",
    windowLabel: "window-1",
    originDeviceId: "local-device",
    mode: "drawer",
    surfaceId: "global",
    trigger: "message",
    executionMode: "user",
    prompt: "Check",
    context: [],
    permissionMode: "supervised",
    collaborationMode: "act",
    engineId: "claude",
    ...extra,
  });

it("launches a worker from the registered desktop's actual serialized channel parent", async () => {
  const { invocationId } = await channelParent();
  expect(fixture.starts.get(invocationId)).toMatchObject({
    origin_device_id: "local-device",
    engine: { id: "claude", channel: "channel", space: "alpha" },
    conversation_id: "current-thread",
    profile: "local",
    window_label: "window-1",
  });
  expect(
    await call(
      "worker-start",
      { spec: "Check", worktree: "new-child", engine: "codex" },
      invocationId,
    ),
  ).toMatchObject({
    state: "done",
    result: { dispatch: { status: "dispatched" } },
  });
  const child = [...fixture.starts.values()][1]!;
  expect(child).toMatchObject({
    parent_run_id: invocationId,
    delegated_from: invocationId,
    conversation_id: "",
    profile: "local",
    window_label: "window-1",
    execution_mode: "user",
    engine: { id: "codex", space: "alpha", fresh: true },
    worker_worktree: "new-child",
    permission_mode: "supervised",
  });
  expect(child.origin_device_id).toBeUndefined();
});

it.each(["hosted", "other", "revoked", "session"])(
  "refuses worker checkout when the registered coordinator is %s",
  async (reason) => {
    const { invocationId } = await channelParent({
      hosted: reason === "hosted",
      originDeviceId: reason === "other" ? "other-device" : "local-device",
    });
    if (reason === "revoked") fixture.device = "replacement";
    if (reason === "session") fixture.session++;
    await call("worker-start", { spec: "Check", worktree: "new-child" }, invocationId);
    expect(fixture.launches).toBe(1);
  },
);

it.each(["new-child", "new-top-level"])(
  "keeps approved %s intent through native dispatch and retained results",
  async (worktree) => {
    const args = {
      requestId: "checkout-1",
      spec: "Check code",
      worktree,
      engine: "codex",
    };
    expect(await call("worker-start", args)).toMatchObject({
      state: "done",
      result: { dispatch: { worktree, status: "dispatched" } },
    });
    const [worker] = fixture.starts.keys();
    expect(fixture.starts.get(worker!)).toMatchObject({
      worker_worktree: worktree,
      parent_run_id: "p",
      conversation_id: "",
      permission_mode: "supervised",
      engine: expect.objectContaining({ id: "codex", fresh: true }),
    });
    const { threadRuns } = await import("./host");
    const history = await threadRuns("p", "conversation", new AbortController().signal);
    expect(history.runs[0]?.retained).toMatchObject([
      { worktree, worktreeId: worker!.replace("invocation_", "worker_") },
    ]);
    expect(await call("worker-start", { ...args, worktree: undefined })).toMatchObject({
      state: "failed",
    });
    const other = worktree === "new-child" ? "new-top-level" : "new-child";
    expect(await call("worker-start", { ...args, worktree: other })).toMatchObject({
      state: "failed",
    });
    expect(fixture.launches).toBe(1);
  },
);

it("will not silently nest a top-level worktree on an older host", async () => {
  fixture.topLevel = false;
  expect(await call("worker-start", { spec: "Check", worktree: "new-top-level" })).toMatchObject({
    state: "done",
    result: { dispatch: { status: "failed" } },
  });
  expect(fixture.launches).toBe(0);
});

it("refuses arbitrary paths, attached browsers and hosts missing checkout support", async () => {
  const args = { spec: "Check code", worktree: "new-child" };
  expect(await call("worker-start", { ...args, worktree: "../other" })).toMatchObject({
    state: "failed",
  });
  expect(await call("worker-start", { ...args, browser: true })).toMatchObject({
    state: "done",
    result: { dispatch: { status: "failed" } },
  });
  fixture.checkout = false;
  expect(await call("worker-start", args)).toMatchObject({
    state: "done",
    result: { dispatch: { status: "failed" } },
  });
  expect(fixture.launches).toBe(0);
});

it("settles definite checkout refusals without dropping the selector on replay", async () => {
  fixture.rejectCheckout = true;
  const args = { spec: "Review", worktree: "new-child", requestId: "no-checkout" };
  for (let attempt = 0; attempt < 2; attempt++) {
    expect(await call("worker-start", args)).toMatchObject({
      state: "done",
      result: { dispatch: { status: "failed" }, error: expect.stringContaining("linked worktree") },
    });
    fixture.rejectCheckout = false;
  }
  expect(fixture.launches).toBe(0);
});

it("refuses a disabled CLI and a Space revoked during preparation", async () => {
  fixture.codex = false;
  expect(await call("worker-start", { spec: "Check", engine: "codex" })).toMatchObject({
    state: "done",
    result: { dispatch: { status: "failed" } },
  });
  fixture.codex = true;
  fixture.changed = true;
  expect(await call("worker-start", { spec: "Build", engine: "codex" })).toMatchObject({
    state: "failed",
  });
  expect(fixture.starts.size).toBe(0);
});

vi.mock("@/features/settings", () => ({ useSettingsStore: { getState: () => ({}) } }));
vi.mock("@/features/agents/runs/local-run/run_space", () => ({}));
vi.mock("@/features/agents/engines/engine_run", () => ({}));
vi.mock("@/features/agents/personal/project_names", () => ({}));
vi.mock("@/features/agents/kit/agent_kit", () => ({}));
vi.mock("@/features/agents/spaces-gateway/spaces_gateway", () => ({}));
vi.mock("@/features/agents/runs/invocations/local_ai_settings", () => ({}));
it("does not substitute a different effort or model when a CLI lacks the requested level", async () => {
  const answer = await call("worker-start", {
    spec: "Check",
    engine: "codex",
    model: "gpt-5",
    effort: "other",
  });
  expect(answer).toMatchObject({
    state: "done",
    result: { dispatch: { status: "failed" }, error: expect.stringContaining("effort") },
  });
  expect(fixture.starts.size).toBe(0);
});

it("reconstructs the dispatch from the exact recorded local invocation on an early worker note", async () => {
  fixture.failAfterStart = true;
  const args = {
    requestId: "recovery",
    engine: "codex",
    model: "gpt-5",
    effort: "high",
    spec: "Check",
  };
  expect(await call("worker-start", args)).toMatchObject({ state: "uncertain" });
  const [id] = fixture.starts.keys();
  expect(await call("send", { to: "coordinator", body: "first update" }, id)).toMatchObject({
    state: "done",
  });
  expect(await call("request-show", { requestId: "recovery" })).toMatchObject({
    state: "done",
    result: {
      state: "completed",
      receipt: { dispatch: { engine: "codex", workerId: id, effort: "high" } },
    },
  });
  expect(await call("check", {})).toMatchObject({ result: { count: 1 } });
  expect(fixture.launches).toBe(1);
});

it("does not treat preparation as startup, and recovers a late native confirmation from another parent in the same conversation", async () => {
  fixture.failAfterStart = true;
  fixture.followState = "missing";
  expect(await call("worker-start", { requestId: "recover", spec: "Inspect" })).toMatchObject({
    state: "uncertain",
  });
  const [id] = fixture.starts.keys();
  expect(await call("request-show", { requestId: "recover" })).toMatchObject({
    result: { state: "pending" },
  });
  await rememberRun(
    "later",
    "conversation",
    { agentId: "ada", spaceId: "alpha", windowLabel: "chat" } as AiInvocationRequest,
    [],
    { account: "me", engineId: "claude" },
  );
  fixture.followState = "completed";
  expect(await call("request-show", { requestId: "recover" }, "later")).toMatchObject({
    state: "done",
    result: { state: "completed", receipt: { dispatch: { workerId: id } } },
  });
  expect(await call("worker-list", {}, "later")).toMatchObject({
    result: { workers: [{ workerId: id, status: "completed" }] },
  });
  expect(fixture.launches).toBe(1);
});

it("does not recover a deterministic ID with a different recorded owner", async () => {
  fixture.failAfterStart = true;
  expect(await call("worker-start", { requestId: "fence", spec: "Inspect" })).toMatchObject({
    state: "uncertain",
  });
  const [id] = fixture.starts.keys();
  await rememberRun(
    id!,
    "",
    { agentId: "ada", spaceId: "alpha", windowLabel: "chat" } as AiInvocationRequest,
    [],
    { account: "other", parentRunId: "p", engineId: "claude" },
  );
  expect(await call("request-show", { requestId: "fence" })).toMatchObject({
    result: { state: "pending" },
  });
  expect(fixture.launches).toBe(1);
});

const selected = {
  spec: "Inspect",
  requestId: "pick-repo",
  worktree: "new-top-level",
  repo: "gitlab.com/org/group/project",
  baseBranch: "release/Feature-1.0",
};
it("carries an explicit private repository and branch through the real local bridge exactly once", async () => {
  expect(await call("worker-start", selected)).toMatchObject({
    state: "done",
    result: {
      dispatch: { status: "dispatched", repo: selected.repo, baseBranch: selected.baseBranch },
    },
  });
  const [worker] = fixture.starts.keys();
  expect(fixture.starts.get(worker!)).toMatchObject({
    worker_repo: selected.repo,
    worker_base_branch: selected.baseBranch,
    worker_worktree: "new-top-level",
    parent_run_id: "p",
    conversation_id: "",
    permission_mode: "supervised",
    device_contexts: [],
    engine: expect.objectContaining({ id: "claude", fresh: true }),
  });
  expect(await loadRunEntry(worker!)).toMatchObject({
    workerRepo: selected.repo,
    workerBaseBranch: selected.baseBranch,
  });
  expect(await call("worker-start", selected)).toMatchObject({ state: "done" });
  for (const patch of [
    { baseBranch: "main" },
    { repo: "github.com/other/repo" },
    { repo: undefined },
    { repo: undefined, baseBranch: undefined },
  ])
    expect(await call("worker-start", { ...selected, ...patch })).toMatchObject({
      state: "failed",
    });
  expect(fixture.launches).toBe(1);
});
it("dispatches a ready task with only a selected branch and without channel repo override", async () => {
  const { invocationId } = await channelParent();
  await call("run-create", { objective: "Review" }, invocationId);
  const created = await call("task-create", { spec: "Review code" }, invocationId);
  const { task } = (created as { result: { task: { id: string } } }).result;
  expect(
    await call(
      "dispatch",
      { task: task.id, engine: "codex", worktree: "new-child", baseBranch: "QA/Next" },
      invocationId,
    ),
  ).toMatchObject({
    state: "done",
    result: { dispatch: { status: "dispatched", baseBranch: "QA/Next" } },
  });
  const child = [...fixture.starts.values()].at(-1)!;
  expect(child).toMatchObject({
    parent_run_id: invocationId,
    worker_base_branch: "QA/Next",
    worker_worktree: "new-child",
  });
  expect(child).not.toHaveProperty("worker_repo");
  expect(await call("worker-start", selected, invocationId)).toMatchObject({
    result: { dispatch: { status: "failed" } },
  });
  expect(fixture.launches).toBe(2);
});
it("never falls back to a default checkout on a stale host", async () => {
  fixture.selector = false;
  expect(await call("worker-start", selected)).toMatchObject({
    state: "done",
    result: { dispatch: { status: "failed" } },
  });
  expect(
    await call("worker-start", { spec: "Other", worktree: "new-child", baseBranch: "main" }),
  ).toMatchObject({ result: { dispatch: { status: "failed" } } });
  expect(fixture.launches).toBe(0);
});
it.each(["workerRepo", "workerBaseBranch", "workerWorktree"])(
  "fences a changed %s during lost-ack recovery",
  async (key) => {
    fixture.failAfterStart = true;
    expect(await call("worker-start", selected)).toMatchObject({ state: "uncertain" });
    const [worker] = fixture.starts.keys();
    const context = [...settings.values()]
      .map(
        ({ state }) =>
          (state as { runs?: Record<string, Record<string, unknown>> })?.runs?.[worker!],
      )
      .find(Boolean)!;
    const previous = context[key];
    context[key] = "different";
    expect(await call("request-show", { requestId: selected.requestId })).toMatchObject({
      result: { state: "pending" },
    });
    expect(await call("send", { body: "check", to: "coordinator" }, worker)).toMatchObject({
      state: "failed",
    });
    context[key] = previous;
    expect(await call("request-show", { requestId: selected.requestId })).toMatchObject({
      result: {
        state: "completed",
        receipt: {
          dispatch: { workerId: worker, repo: selected.repo, baseBranch: selected.baseBranch },
        },
      },
    });
    expect(fixture.launches).toBe(1);
  },
);
