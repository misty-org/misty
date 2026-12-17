import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { clearWorkflowCheckpoints, saveWorkflowCheckpoint } from "./workflow_checkpoints";
import { WorkflowCheckpointsStrip } from "./WorkflowCheckpointsStrip";

describe("WorkflowCheckpointsStrip", () => {
  const scope = "wf-cp-strip-test";
  const runId = "run-42";

  afterEach(() => {
    cleanup();
    clearWorkflowCheckpoints(scope, runId);
  });

  it("renders reactive checkpoints and clears them on click", () => {
    saveWorkflowCheckpoint(scope, {
      runId,
      stepId: "step-1",
      branchId: "main",
      outputHash: "abc",
      outputPreview: "Approved in inbox",
    });

    render(<WorkflowCheckpointsStrip scope={scope} runId={runId} />);
    expect(screen.getByText("Workflow checkpoints (1)")).toBeTruthy();
    expect(screen.getByText("step-1")).toBeTruthy();
    expect(screen.getByText("Approved in inbox")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Clear" }));
    expect(screen.queryByText("step-1")).toBeNull();
  });
});
