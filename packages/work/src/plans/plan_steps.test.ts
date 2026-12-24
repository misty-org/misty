import { expect, it } from "vitest";
import { planSteps, withPlanSteps } from "./plan_steps";

const plan =
  "# Ship\n\n- a note\n- another\n- a third\n\n## Steps\n\n1. First\n   - part\n2. [ ] Second\n\nDone.\n";

it("finds the numbered steps, with what is under them", () => {
  const found = planSteps(plan);
  expect(found?.steps).toEqual([
    { title: "First", detail: "- part" },
    { title: "Second", detail: "" },
  ]);
  expect(found?.start).toBe(1);
});

it("puts changed steps back and leaves the rest of the plan alone", () => {
  const found = planSteps(plan)!;
  expect(withPlanSteps(found, [found.steps[1]!, { title: "New", detail: "one\n\ntwo" }])).toBe(
    "# Ship\n\n- a note\n- another\n- a third\n\n## Steps\n\n1. Second\n2. New\n   one\n\n   two\n\nDone.\n",
  );
});

it("has no steps to offer for a plan without a list", () => {
  expect(planSteps("# Ship\n\nJust do it.")).toBeNull();
});
