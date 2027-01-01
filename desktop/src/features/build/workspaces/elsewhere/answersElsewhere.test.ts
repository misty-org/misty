import { beforeEach, expect, it, vi } from "vitest";
import type { ItemOf } from "@misty/agent-kit/turns/turnItemTypes";

const run = vi.hoisted(() => ({ answerElsewhere: vi.fn(), placeOfRun: vi.fn() }));
vi.mock("./runElsewhere", () => run);

import { questionsElsewhere } from "./answersElsewhere";

const plan = (state = "waiting") =>
  ({
    id: "p1",
    turnId: "run_one",
    type: "proposed_plan",
    review: { state, requestId: "ask_plan" },
  }) as unknown as ItemOf<"proposed_plan">;

beforeEach(() => {
  vi.resetAllMocks();
  run.placeOfRun.mockReturnValue({ session: "sess_one" });
});

it("sends the answers to the computer that asked", async () => {
  await questionsElsewhere("claude").answerQuestion("run_one", "ask_one", { "Which?": "Blue" });
  expect(run.answerElsewhere).toHaveBeenCalledWith("run_one", "ask_one", {
    kind: "input",
    answer: { "Which?": "Blue" },
  });
});

it("skips a question the way each agent expects", async () => {
  await questionsElsewhere("claude").answerQuestion("run_one", "ask_one", null);
  await questionsElsewhere("codex").answerQuestion("run_one", "ask_one", null);
  expect(run.answerElsewhere.mock.calls.map(([, , answer]) => answer)).toEqual([
    { kind: "input", answer: {} },
    { kind: "approval", answer: { decision: "deny" } },
  ]);
});

it("approves a plan, or sends back what to change", async () => {
  const { decidePlan } = questionsElsewhere("claude");
  expect(await decidePlan(plan(), "approve")).toEqual({
    review: { status: "approved" },
    native: true,
    continueInAuto: false,
  });
  expect(await decidePlan(plan(), "request_changes", "Smaller steps")).toMatchObject({
    review: { status: "changes_requested" },
  });
  expect(run.answerElsewhere.mock.calls).toEqual([
    ["run_one", "ask_plan", { kind: "plan", answer: { plan: "approve" } }],
    [
      "run_one",
      "ask_plan",
      { kind: "plan", answer: { plan: "keep_planning", note: "Smaller steps" } },
    ],
  ]);
});

it("tells nobody when a plan is left for later or its turn is over", async () => {
  const { decidePlan } = questionsElsewhere("claude");
  await decidePlan(plan(), "defer");
  run.placeOfRun.mockReturnValue(undefined);
  expect(await decidePlan(plan(), "approve")).toMatchObject({
    native: false,
    continueInAuto: true,
  });
  expect(run.answerElsewhere).not.toHaveBeenCalled();
});
