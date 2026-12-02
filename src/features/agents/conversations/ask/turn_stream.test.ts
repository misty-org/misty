import { beforeEach, describe, expect, it, vi } from "vitest";

const calls = vi.hoisted(() => ({
  apply: vi.fn(),
  patch: vi.fn(),
  continueAfter: vi.fn(),
  awaitUser: vi.fn(),
  resume: vi.fn(),
  settleExecution: vi.fn(),
  loadAgents: vi.fn(),
  afterSettled: vi.fn(),
  setAccount: vi.fn(),
  refresh: vi.fn(),
  hostContext: vi.fn(),
  settleRun: vi.fn(),
  epoch: 1,
}));

vi.mock("@/features/agents/plans/agent_collaboration", () => ({
  useCollaborationStore: { getState: () => ({ afterRunSettled: calls.afterSettled }) },
}));
vi.mock("@/features/agents/runs/jobs/execution_handoff", () => ({
  awaitUserForExecution: calls.awaitUser,
  resumeExecutionAfterWait: calls.resume,
}));
vi.mock("@/features/agents/runs/local-execution/local_execution_state", () => ({
  settleLocalExecution: calls.settleExecution,
}));
vi.mock("@/features/agents/personal/personal_agents_store", () => ({
  usePersonalAgentsStore: { getState: () => ({ load: calls.loadAgents }) },
}));
vi.mock("@/features/agents/conversations/state/global_misty_actions", () => ({
  globalMistyError: (error: unknown) => `wrapped:${String((error as Error).message)}`,
}));
vi.mock("@/features/agents/conversations/state/misty_store_updates", () => ({
  applyGlobalInvocationEvent: calls.apply,
  patchConversationMessage: calls.patch,
}));
vi.mock("./settle_run", () => ({ settleRun: calls.settleRun }));
vi.mock("@/features/agents/conversations/context/context_bridge", () => ({
  requestHostContext: calls.hostContext,
}));
vi.mock("@/features/agents/conversations/context/screen_requests", () => ({
  continueAfterScreenRequest: calls.continueAfter,
}));
vi.mock("./misty_submission_epoch", () => ({ submissionEpoch: () => calls.epoch }));
vi.mock("@/features/agents/interventions/store", () => ({
  useAgentInterventions: {
    getState: () => ({ setAccount: calls.setAccount, refresh: calls.refresh }),
  },
}));

import { turnStreamHandlers } from "./turn_stream";

const turn = {
  accountId: "acct",
  epoch: 1,
  invocationId: "run-1",
  conversationId: "c1",
  assistantMessageId: "m1",
  spaceId: "space",
};

function harness(extra: Record<string, unknown> = {}) {
  let state: Record<string, unknown> = {
    accountId: "acct",
    invocationId: "run-1",
    conversations: [{ id: "c1", messages: [{ id: "m1", content: "partial" }] }],
    loadConversations: vi.fn(),
    ...extra,
  };
  const set = vi.fn((patch: Record<string, unknown>) => {
    state = { ...state, ...patch };
  });
  const get = () => state;
  return { set, get, state: () => state };
}

const handlers = (
  h: ReturnType<typeof harness>,
  more: Partial<typeof turn> & Record<string, unknown> = {},
) => turnStreamHandlers(h.set as never, h.get as never, { ...turn, ...more });

beforeEach(() => {
  for (const value of Object.values(calls)) if (typeof value === "function") value.mockReset();
  calls.epoch = 1;
  calls.hostContext.mockResolvedValue(undefined);
});

describe("turnStreamHandlers", () => {
  it("ignores events from another account, epoch or run", () => {
    const h = harness({ accountId: "other" });
    handlers(h).onEvent!({ type: "response.delta" } as never);
    calls.epoch = 2;
    handlers(harness()).onEvent!({ type: "response.delta" } as never);
    calls.epoch = 1;
    handlers(harness({ invocationId: "run-9" })).onEvent!({ type: "response.delta" } as never);
    expect(calls.apply).not.toHaveBeenCalled();
  });

  it("applies events and, once completed, continues screen requests and settles the run's follow-ups", () => {
    const h = harness();
    handlers(h, { executionTaskId: "task-1" }).onEvent!({ type: "invocation.completed" } as never);
    expect(calls.apply).toHaveBeenCalledWith(h.set, h.get, "c1", "m1", {
      type: "invocation.completed",
    });
    expect(calls.continueAfter).toHaveBeenCalled();
    expect(calls.settleExecution).toHaveBeenCalledWith("finished", "task-1");
    expect(calls.loadAgents).toHaveBeenCalledWith("acct");
    expect(calls.afterSettled).toHaveBeenCalledWith("c1");
  });

  it("pauses the execution when the run fails or is canceled", () => {
    handlers(harness(), { executionTaskId: "task-1" }).onEvent!({
      type: "invocation.failed",
    } as never);
    expect(calls.settleExecution).toHaveBeenCalledWith("paused", "task-1");
  });

  it("waits for the person on an intervention and resumes on progress", () => {
    const h = harness();
    const on = handlers(h, { executionTaskId: "task-1" }).onEvent!;
    on({ type: "assistant.status", phase: "awaiting_intervention" } as never);
    expect(calls.awaitUser).toHaveBeenCalledWith("task-1");
    expect(calls.setAccount).toHaveBeenCalledWith("acct");
    expect(calls.refresh).toHaveBeenCalled();
    on({ type: "tool.started" } as never);
    on({ type: "assistant.status", phase: "intervention_resume_pending" } as never);
    expect(calls.resume).toHaveBeenCalledTimes(2);
  });

  it("holds a proposed artifact and clears it once applied", () => {
    const h = harness();
    const on = handlers(h, { sourcePaneId: "pane" }).onEvent!;
    on({ type: "artifact.proposed", artifact: { id: "art" } } as never);
    expect(calls.patch).toHaveBeenCalledWith(h.set, h.get, "c1", "m1", { artifact: { id: "art" } });
    expect(h.state()).toMatchObject({
      pendingArtifact: { id: "art" },
      artifactPaneId: "pane",
      artifactConversationId: "c1",
    });
    on({ type: "effect.applied" } as never);
    expect(h.state().pendingArtifact).toBeUndefined();
    expect(calls.hostContext).toHaveBeenCalledWith(
      expect.objectContaining({ accountId: "acct", spaceId: "space", paneId: "pane" }),
    );
  });

  it("shows an error when the host context can't be sent", async () => {
    calls.hostContext.mockRejectedValue(new Error("host gone"));
    const h = harness();
    handlers(h, { sourcePaneId: "pane" }).onEvent!({ type: "response.delta" } as never);
    await vi.waitFor(() => expect(h.state().error).toBe("wrapped:host gone"));
  });

  it("settles the run as failed when the stream breaks, keeping what was written", () => {
    const h = harness();
    handlers(h, { executionTaskId: "task-1" }).onError!(new Error("socket closed"));
    expect(calls.settleRun).toHaveBeenCalledWith(h.set, h.get, {
      state: "failed",
      conversationId: "c1",
      error: "socket closed",
      patch: { content: "partial" },
    });
    expect(calls.settleExecution).toHaveBeenCalledWith("paused", "task-1");
    expect(h.state().loadConversations).toHaveBeenCalledWith(true);
  });

  it("says the stream was lost when nothing was written, and ignores a stale stream's error", () => {
    const h = harness({ conversations: [{ id: "c1", messages: [] }] });
    handlers(h).onError!(new Error("gone"));
    expect(calls.settleRun.mock.calls[0]![2].patch.content).toMatch(/lost the response stream/);
    calls.settleRun.mockReset();
    handlers(harness({ invocationId: "other" })).onError!(new Error("gone"));
    expect(calls.settleRun).not.toHaveBeenCalled();
  });
});
