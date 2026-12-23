import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { NoticeViewport, TooltipProvider, resetNotices } from "@misty/ui";
import { AgentPlanCard } from "./AgentPlanCard";
import { useCollaborationStore } from "./store";
import type { AgentPlan } from "@misty/work/plans/plan_types";

const plan: AgentPlan = {
  id: "plan-2",
  conversationId: "c1",
  version: 2,
  author: "agent",
  state: "proposed",
  progress: {},
  createdAt: "2026-11-30T00:00:00Z",
  updatedAt: "2026-11-30T00:00:00Z",
  plan: {
    title: "Ship the pricing page",
    summary: "Two steps to ship it.",
    steps: [
      { id: "step-1", title: "Read the current page", risk: "read" },
      {
        id: "step-2",
        title: "Publish the new prices",
        risk: "consequential",
        detail: "Only after review",
      },
    ],
    assumptions: ["Prices are final"],
    successCriteria: ["Page shows the new prices"],
  },
};

const original = useCollaborationStore.getState();
const approvePlan = vi.fn();
const rejectPlan = vi.fn();
const revisePlan = vi.fn();

beforeEach(() => {
  resetNotices();
  approvePlan.mockReset();
  rejectPlan.mockReset();
  revisePlan.mockReset();
  useCollaborationStore.setState({ approvePlan, rejectPlan, revisePlan });
});

afterEach(() => {
  cleanup();
  useCollaborationStore.setState({
    approvePlan: original.approvePlan,
    rejectPlan: original.rejectPlan,
    revisePlan: original.revisePlan,
  });
});

function show(extra: Partial<Parameters<typeof AgentPlanCard>[0]> = {}) {
  const onRun = vi.fn();
  const onKeepPlanning = vi.fn();
  render(
    <TooltipProvider>
      <AgentPlanCard
        plan={plan}
        working={false}
        onRun={onRun}
        onKeepPlanning={onKeepPlanning}
        {...extra}
      />
      <NoticeViewport />
    </TooltipProvider>,
  );
  return { onRun, onKeepPlanning };
}

describe("a plan an agent proposes", () => {
  it("lays out its steps, what it assumes and when it's done", () => {
    show({
      history: [
        {
          id: "plan-1",
          version: 1,
          author: "user",
          title: "First try",
          state: "superseded",
          createdAt: "",
        },
        { id: "plan-2", version: 2, author: "agent", title: "x", state: "proposed", createdAt: "" },
      ],
    });
    expect(
      screen.getByRole("region", { name: "Proposed plan: Ship the pricing page" }),
    ).toBeTruthy();
    expect(screen.getByText("Two steps to ship it.")).toBeTruthy();
    expect(screen.getByText("Read the current page")).toBeTruthy();
    expect(screen.getByText("Prices are final")).toBeTruthy();
    expect(screen.getByText("Page shows the new prices")).toBeTruthy();
    expect(screen.getByText("1 earlier version")).toBeTruthy();
    expect(screen.getByText(/Edited by you/)).toBeTruthy();
  });

  it("runs the plan once approved", async () => {
    approvePlan.mockResolvedValue("Run the approved plan");
    const { onRun } = show();
    fireEvent.click(screen.getByRole("button", { name: "Run plan" }));
    await waitFor(() => expect(onRun).toHaveBeenCalledWith("Run the approved plan"));
    expect(approvePlan).toHaveBeenCalledWith(plan);
  });

  it("can't be run or changed while the agent is working", () => {
    show({ working: true });
    for (const name of ["Run plan", "Edit", "Dismiss"])
      expect((screen.getByRole("button", { name }) as HTMLButtonElement).disabled).toBe(true);
    expect(
      (screen.getByRole("button", { name: "Keep planning" }) as HTMLButtonElement).disabled,
    ).toBe(false);
  });

  it("says why dismissing failed", async () => {
    rejectPlan.mockRejectedValue(new Error("The plan changed meanwhile"));
    show();
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(await screen.findByText("The plan changed meanwhile")).toBeTruthy();
  });

  it("keeps planning when asked", () => {
    const { onKeepPlanning } = show();
    fireEvent.click(screen.getByRole("button", { name: "Keep planning" }));
    expect(onKeepPlanning).toHaveBeenCalled();
  });
});

describe("editing a plan", () => {
  it("saves the person's changes as a new version", async () => {
    revisePlan.mockResolvedValue(undefined);
    show();
    fireEvent.click(screen.getByRole("button", { name: "Edit" }));
    fireEvent.change(screen.getByRole("textbox", { name: "Plan title" }), {
      target: { value: " Ship it " },
    });
    fireEvent.change(screen.getByRole("textbox", { name: "Step 1 title" }), {
      target: { value: "Check prices" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Add step" }));
    fireEvent.change(screen.getByRole("textbox", { name: "Step 3 title" }), {
      target: { value: "Tell the team" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Remove step 2" }));
    fireEvent.click(screen.getByRole("button", { name: "Save as new version" }));
    await waitFor(() => expect(revisePlan).toHaveBeenCalled());
    const [, payload] = revisePlan.mock.calls[0]!;
    expect(payload.title).toBe("Ship it");
    expect(
      payload.steps.map((step: { id: string; title: string }) => [step.id, step.title]),
    ).toEqual([
      ["step-1", "Check prices"],
      ["step-3", "Tell the team"],
    ]);
    expect(await screen.findByRole("button", { name: "Run plan" })).toBeTruthy();
  });

  it("won't save a step with no title, and goes back on Cancel", () => {
    show();
    fireEvent.click(screen.getByRole("button", { name: "Edit" }));
    fireEvent.change(screen.getByRole("textbox", { name: "Step 1 title" }), {
      target: { value: "  " },
    });
    expect(
      (screen.getByRole("button", { name: "Save as new version" }) as HTMLButtonElement).disabled,
    ).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.getByRole("button", { name: "Run plan" })).toBeTruthy();
  });

  it("says why the new version couldn't be saved", async () => {
    revisePlan.mockRejectedValue(new Error("Plan is no longer open"));
    show();
    fireEvent.click(screen.getByRole("button", { name: "Edit" }));
    fireEvent.click(screen.getByRole("button", { name: "Save as new version" }));
    expect(await screen.findByText("Plan is no longer open")).toBeTruthy();
  });
});
