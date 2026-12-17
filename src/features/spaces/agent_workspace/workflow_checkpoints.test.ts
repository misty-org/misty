import { describe, expect, it } from "vitest";
import {
  clearWorkflowCheckpoints,
  getWorkflowCheckpoint,
  isValidWorkflowEffect,
  isValidWorkflowTrigger,
  listWorkflowCheckpoints,
  saveWorkflowCheckpoint,
  stopWorkflowTarget,
} from "./workflow_checkpoints";

describe("workflow_checkpoints", () => {
  it("persists, lists, and clears workflow output checkpoints", () => {
    const scope = "acct:default:win:wf-1";
    saveWorkflowCheckpoint(scope, {
      runId: "run-1",
      stepId: "step-a",
      branchId: "branch-1",
      outputHash: "abc123",
      outputPreview: "Lint passed",
    });
    saveWorkflowCheckpoint(scope, {
      runId: "run-1",
      stepId: "step-b",
      branchId: "branch-2",
      outputHash: "def456",
      outputPreview: "Tests passed",
    });

    expect(getWorkflowCheckpoint(scope, "run-1", "step-a")?.outputPreview).toBe("Lint passed");
    expect(listWorkflowCheckpoints(scope, "run-1")).toHaveLength(2);

    clearWorkflowCheckpoints(scope, "run-1");
    expect(listWorkflowCheckpoints(scope, "run-1")).toEqual([]);
  });

  it("validates declarative workflow triggers and dynamic effects", () => {
    expect(isValidWorkflowTrigger({ kind: "manual" })).toBe(true);
    expect(isValidWorkflowTrigger({ kind: "schedule", cron: "0 9 * * *" })).toBe(true);
    expect(isValidWorkflowTrigger({ kind: "schedule" })).toBe(false);
    expect(isValidWorkflowTrigger({ kind: "eval" })).toBe(false);

    expect(isValidWorkflowEffect({ kind: "spawn-branch", label: "Review" })).toBe(true);
    expect(isValidWorkflowEffect({ kind: "checkpoint-pause", targetStepId: "s-1" })).toBe(true);
    expect(isValidWorkflowEffect({ kind: "exec-arbitrary" })).toBe(false);
  });

  it("reports targeted stop outcomes without throwing", async () => {
    expect(
      await stopWorkflowTarget({
        targetKind: "subagent",
        targetId: "sub-1",
        stopFn: async () => true,
      }),
    ).toEqual({ targetKind: "subagent", targetId: "sub-1", outcome: "stopped" });

    expect(
      await stopWorkflowTarget({
        targetKind: "branch",
        targetId: "br-2",
        stopFn: async () => false,
      }),
    ).toEqual({ targetKind: "branch", targetId: "br-2", outcome: "already-stopped" });

    const failed = await stopWorkflowTarget({
      targetKind: "step",
      targetId: "st-3",
      stopFn: async () => {
        throw new Error("lease lost");
      },
    });
    expect(failed.outcome).toBe("failed");
    expect(failed.error).toBe("lease lost");
  });
});
