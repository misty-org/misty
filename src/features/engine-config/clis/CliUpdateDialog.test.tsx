import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { CliUpdatePlan } from "./api";
import { CliUpdateDialog } from "./CliUpdateDialog";
import type { CliUpdateFlow, CliUpdateFlowState } from "./use_cli_update_flow";

const plan = (): CliUpdatePlan => ({
  engine: "grok",
  action: "install",
  kind: "native",
  steps: ["curl … | bash"],
  needsHelper: false,
  canRun: true,
  blockers: [],
  platform: "macos",
});

function flowAt(state: Partial<CliUpdateFlowState>): CliUpdateFlow {
  return {
    state: {
      status: "ready",
      plan: null,
      error: null,
      runId: null,
      logs: [],
      step: null,
      ...state,
    },
    begin: vi.fn(async () => {}),
    confirm: vi.fn(async () => {}),
    checkAgain: vi.fn(),
    close: vi.fn(),
  };
}

afterEach(cleanup);

describe("CliUpdateDialog", () => {
  it("installs at once in the first-run dialog", () => {
    const flow = flowAt({ plan: plan() });
    render(<CliUpdateDialog engine="grok" flow={flow} plain />);
    expect(flow.confirm).toHaveBeenCalledOnce();
  });

  it("waits for the person to confirm everywhere else", () => {
    const flow = flowAt({ plan: plan() });
    render(<CliUpdateDialog engine="grok" flow={flow} />);
    expect(flow.confirm).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "Cancel" })).toBeTruthy();
  });
});
