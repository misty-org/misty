import { beforeEach, describe, expect, it, vi } from "vitest";
import { createStore } from "zustand/vanilla";

const host = vi.hoisted(() => ({
  decisions: [] as unknown[][],
  completions: [] as unknown[][],
  applyMode: "server" as string,
  decideFails: undefined as Error | undefined,
  unavailable: undefined as Error | undefined,
}));

vi.mock("./api", () => ({
  aiSurfaceAPI: {
    decideArtifact: vi.fn(async (...args: unknown[]) => {
      host.decisions.push(args);
      if (host.decideFails) throw host.decideFails;
      return { applyMode: host.applyMode, artifact: undefined, result: { ok: true } };
    }),
    completeArtifact: vi.fn(async (...args: unknown[]) => {
      host.completions.push(args);
    }),
  },
}));
vi.mock("@/features/agents/conversations/state/availability", () => ({
  assertMistyAvailable: vi.fn(async () => {
    if (host.unavailable) throw host.unavailable;
  }),
}));

import type { AiSurfaceState } from "./store";
import { consumeInvocationEvent, failInvocation, patchArtifact } from "./store_runtime";
import { artifactActions } from "./store_artifacts";

type Store = ReturnType<typeof makeStore>;
const makeStore = () =>
  createStore<AiSurfaceState>(
    () => ({ sessions: {}, registrations: {}, companion: {} }) as unknown as AiSurfaceState,
  );

const session = (store: Store) => store.getState().sessions["acct:pane"]!;
const consume = (store: Store, event: Record<string, unknown>) =>
  consumeInvocationEvent(store.setState, store.getState, "acct", "pane", event as never);

const artifact = (patch: Record<string, unknown> = {}) => ({
  id: "art-1",
  title: "Rename the file",
  summary: "Renames notes.md",
  idempotencyKey: "idem",
  approvalPolicy: "always_confirm",
  ...patch,
});

describe("consumeInvocationEvent", () => {
  let store: Store;
  beforeEach(() => {
    store = makeStore();
  });

  it("follows the run's state through start, intervention and completion", () => {
    consume(store, { type: "invocation.started", state: "running" });
    expect(session(store).state).toBe("running");
    consume(store, { type: "run.started", runId: "run-1" });
    expect(session(store).runId).toBe("run-1");
    consume(store, { type: "assistant.status", phase: "awaiting_intervention" });
    expect(session(store).state).toBe("awaiting_intervention");
    consume(store, { type: "assistant.status", phase: "intervention_resume_pending" });
    expect(session(store).state).toBe("running");
    consume(store, { type: "assistant.status", phase: "thinking" });
    expect(session(store).state).toBe("running");
    consume(store, { type: "invocation.canceled", state: "canceled" });
    expect(session(store).state).toBe("canceled");
    consume(store, { type: "invocation.completed", state: "completed" });
    expect(session(store).state).toBe("completed");
    for (const type of [
      "effect.applied",
      "undo.available",
      "tool.started",
      "tool.completed",
      "tool.failed",
      "tool.detail",
    ])
      consume(store, { type });
    expect(session(store).messages).toEqual([]);
  });

  it("builds the reply from deltas, a full message and its citations", () => {
    consume(store, { type: "response.delta", delta: "Hel" });
    consume(store, { type: "response.delta", delta: "lo" });
    expect(session(store).messages).toHaveLength(1);
    expect(session(store).messages[0]).toMatchObject({ role: "assistant", content: "Hello" });
    consume(store, { type: "assistant.message", text: "Hello there" });
    consume(store, { type: "citation", citation: { title: "Doc" } });
    expect(session(store).messages[0]).toMatchObject({
      content: "Hello there",
      citations: [{ title: "Doc" }],
    });
    expect(session(store).state).toBe("running");
  });

  it("asks the person to approve a proposed change", () => {
    consume(store, { type: "artifact.proposed", artifact: artifact() });
    expect(session(store).messages[0]!.artifacts).toHaveLength(1);
    expect(store.getState().companion).toMatchObject({
      accountId: "acct",
      paneId: "pane",
      approval: { title: "Rename the file", summary: "Renames notes.md", confirmLabel: "Confirm" },
    });
    consume(store, {
      type: "approval.required",
      artifact: artifact({ id: "art-2", approvalPolicy: "auto" }),
    });
    expect(store.getState().companion.approval?.confirmLabel).toBe("Apply");
  });

  it("fails the run and drops a waiting approval", () => {
    consume(store, { type: "artifact.proposed", artifact: artifact() });
    consume(store, { type: "invocation.failed", error: "Engine crashed" });
    expect(session(store)).toMatchObject({ state: "failed", error: "Engine crashed" });
    expect(store.getState().companion.approval).toBeUndefined();
  });

  it("changes one artifact across the messages", () => {
    consume(store, { type: "artifact.proposed", artifact: artifact() });
    consume(store, { type: "artifact.proposed", artifact: artifact({ id: "art-2" }) });
    patchArtifact(store.setState, store.getState, "acct", "pane", "art-2", {
      state: "applied",
    } as never);
    expect(
      session(store).messages[0]!.artifacts.map((a) => (a as { state?: string }).state),
    ).toEqual([undefined, "applied"]);
    failInvocation(store.setState, store.getState, "acct", "pane", "x");
    expect(session(store).state).toBe("failed");
  });
});

describe("artifactActions", () => {
  let store: Store;
  let actions: ReturnType<typeof artifactActions>;
  beforeEach(() => {
    store = makeStore();
    actions = artifactActions(store.setState, store.getState);
    host.decisions = [];
    host.completions = [];
    host.applyMode = "server";
    host.decideFails = undefined;
    host.unavailable = undefined;
    consume(store, { type: "artifact.proposed", artifact: artifact() });
  });

  const adapter = (patch: Record<string, unknown> = {}) => ({ getContext: () => [], ...patch });
  const state = () =>
    session(store).messages[0]!.artifacts[0] as { state?: string; error?: string };

  it("closes the approval to refine without deciding", async () => {
    await actions.decideArtifact("acct", "pane", adapter() as never, artifact() as never, "refine");
    expect(store.getState().companion.approval).toBeUndefined();
    expect(host.decisions).toEqual([]);
  });

  it("rejects a change", async () => {
    await actions.decideArtifact("acct", "pane", adapter() as never, artifact() as never, "reject");
    expect(state().state).toBe("rejected");
    expect(host.decisions).toEqual([["art-1", "reject", "idem"]]);
  });

  it("applies a server change and offers to undo it", async () => {
    const undone = vi.fn();
    const applied = vi.fn();
    await actions.decideArtifact(
      "acct",
      "pane",
      adapter({ undoArtifact: undone, onArtifactApplied: applied }) as never,
      artifact() as never,
      "accept",
    );
    expect(state().state).toBe("applied");
    expect(applied).toHaveBeenCalledWith(artifact(), { ok: true });
    const undo = store.getState().companion.undo!;
    expect(undo.title).toBe("Undo rename the file");
    await actions.undoLast();
    expect(undone).toHaveBeenCalled();
    expect(store.getState().companion.undo).toBeUndefined();
    await actions.undoLast();
    expect(undone).toHaveBeenCalledTimes(1);
  });

  it("applies a change in the page and says when it is done", async () => {
    vi.useFakeTimers();
    host.applyMode = "client";
    const clear = vi.fn();
    const apply = vi.fn(async () => undefined);
    await actions.decideArtifact(
      "acct",
      "pane",
      adapter({ applyArtifact: apply, highlightArtifactTarget: () => clear }) as never,
      artifact() as never,
      "accept",
    );
    expect(apply).toHaveBeenCalled();
    expect(host.completions).toEqual([["art-1", "applied"]]);
    vi.advanceTimersByTime(1_500);
    expect(clear).toHaveBeenCalled();
    vi.useRealTimers();
  });

  it("marks a change stale when its source moved on", async () => {
    host.applyMode = "client";
    await expect(
      actions.decideArtifact(
        "acct",
        "pane",
        adapter({ applyArtifact: vi.fn(), canApply: () => false }) as never,
        artifact() as never,
        "accept",
      ),
    ).rejects.toThrow("The source changed.");
    expect(state()).toMatchObject({ state: "stale" });
    expect(session(store).state).toBe("failed");
    await vi.waitFor(() =>
      expect(host.completions[0]).toEqual([
        "art-1",
        "failed",
        expect.stringContaining("source changed"),
      ]),
    );
  });

  it("marks a change failed when applying it fails", async () => {
    host.decideFails = new Error("Server down");
    await expect(
      actions.decideArtifact("acct", "pane", adapter() as never, artifact() as never, "accept"),
    ).rejects.toThrow("Server down");
    expect(state()).toMatchObject({ state: "failed", error: "Server down" });
  });

  it("refuses to apply while Misty isn't available in the Space", async () => {
    host.unavailable = new Error("Not available");
    await expect(
      actions.decideArtifact(
        "acct",
        "pane",
        adapter() as never,
        artifact({ target: { spaceId: "s" } }) as never,
        "accept",
      ),
    ).rejects.toThrow("Not available");
    expect(host.decisions).toEqual([]);
  });

  it("ignores an expired undo", async () => {
    store.setState({
      companion: {
        undo: { id: "u", artifactId: "a", title: "Undo", expiresAt: new Date(0).toISOString() },
      },
    } as never);
    await actions.undoLast();
    expect(store.getState().companion.undo).toBeDefined();
  });
});
