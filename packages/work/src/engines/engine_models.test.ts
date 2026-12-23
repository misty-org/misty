import { expect, it } from "vitest";
import {
  effectiveEffort,
  fastSpeed,
  runsFast,
  shownModel,
  withSpeed,
  type EngineModel,
} from "./engine_models";

const models: EngineModel[] = [
  {
    id: "steady",
    label: "Steady",
    default: true,
    efforts: [{ id: "low" }, { id: "medium" }, { id: "high" }],
    defaultEffort: "high",
    fast: { label: "Fast", tier: "priority" },
  },
  { id: "small", label: "Small", default: false },
];

it("shows the default until something is chosen, and keeps a model that is gone in sight", () => {
  expect(shownModel(models, "")).toMatchObject({ value: "steady", label: "Steady" });
  expect(shownModel(models, "small").label).toBe("Small");
  const gone = shownModel(models, "retired");
  expect(gone.value).toBe("retired");
  expect(gone.list.map((model) => model.id)).toEqual(["retired", "steady", "small"]);
  expect(shownModel(undefined, "").label).toBe("Default model");
});

it("uses the chosen effort only when the model has it", () => {
  const model = models[0];
  expect(effectiveEffort({ engine: "claude", model, chosen: "low", remembered: "medium" })).toBe(
    "low",
  );
  expect(effectiveEffort({ engine: "claude", model, chosen: "max", remembered: "medium" })).toBe(
    "medium",
  );
  expect(effectiveEffort({ engine: "claude", model })).toBe("high");
  expect(effectiveEffort({ engine: "claude", model: models[1], chosen: "low" })).toBe("");
});

it("turns an agent's faster speed on and off without touching the other's", () => {
  expect(fastSpeed("claude", models[0])?.tier).toBe("priority");
  expect(fastSpeed("gemini", models[0])).toBeUndefined();
  const off = { claudeFastMode: null, codexServiceTier: "priority" };
  const on = withSpeed("claude", off, "priority", true);
  expect(on).toEqual({ claudeFastMode: true, codexServiceTier: "priority" });
  expect(runsFast("claude", on, "priority")).toBe(true);
  expect(runsFast("codex", withSpeed("codex", on, "priority", false), "priority")).toBe(false);
});
