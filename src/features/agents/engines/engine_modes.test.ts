import { expect, it } from "vitest";
import {
  DEFAULT_PERMISSION_MODE,
  effectivePermissionMode,
} from "@/features/agents/plans/permission_mode";
import {
  migrateSavedMode,
  mistyModesOf,
  modeFromCommand,
  resolveEngineMode,
  type EngineModeOption,
} from "./engine_modes";

const claude = mistyModesOf([
  { id: "default", label: "Manual", kind: "asks" },
  { id: "acceptEdits", label: "Accept edits", kind: "edits" },
  { id: "plan", label: "Plan", kind: "plans" },
  { id: "bypassPermissions", label: "Bypass permissions", kind: "no_asking" },
]);
const askOrPlan = mistyModesOf([
  { id: "default", label: "Default", kind: "asks" },
  { id: "ask", label: "Ask", kind: "asks" },
  { id: "plan", label: "Plan", kind: "plans" },
]);
const agy = mistyModesOf([
  { id: "default", label: "Default", kind: "asks" },
  { id: "accept-edits", label: "Accept edits", kind: "edits" },
  { id: "plan", label: "Plan", kind: "plans" },
  { id: "auto", label: "Auto", kind: "no_asking" },
]);

it("offers Misty's four modes, one for each kind the engine enforces, on the engine's own controls", () => {
  expect(claude.map((mode) => [mode.id, mode.label, mode.native])).toEqual([
    ["supervised", "Supervised", "default"],
    ["accept-edits", "Accept edits", "acceptEdits"],
    ["plan", "Plan", "plan"],
    ["full-access", "Full access", "bypassPermissions"],
  ]);
  expect(askOrPlan.map((mode) => mode.id)).toEqual(["supervised", "plan"]);
});

it("reads a saved mode by Misty's id or the engine's own", () => {
  expect(resolveEngineMode(claude, "accept-edits")?.native).toBe("acceptEdits");
  expect(resolveEngineMode(claude, "acceptEdits")?.id).toBe("accept-edits");
  expect(resolveEngineMode(claude, "bypassPermissions")?.id).toBe("full-access");
  expect(resolveEngineMode(claude, "plan")?.kind).toBe("plans");
});

it("never reads an old saved auto as an engine's no-asking mode", () => {
  expect(resolveEngineMode(agy, "auto")?.id).toBe("accept-edits");
  expect(resolveEngineMode(claude, "auto")?.id).toBe("accept-edits");
  expect(migrateSavedMode(agy, "auto")).toBe("accept-edits");
  expect(migrateSavedMode(agy, "bypass")).toBe("full-access");
  expect(migrateSavedMode(claude, "default")).toBe("supervised");
  expect(migrateSavedMode(claude, "")).toBeUndefined();
});

it("falls back to Supervised for a saved mode the engine doesn't offer", () => {
  expect(resolveEngineMode(askOrPlan, "auto")?.id).toBe("supervised");
  expect(resolveEngineMode(askOrPlan, "bypass")?.id).toBe("supervised");
  expect(resolveEngineMode(askOrPlan, "full-access")?.id).toBe("supervised");
  expect(resolveEngineMode(claude, undefined)?.id).toBe("accept-edits");
  expect(resolveEngineMode(askOrPlan, undefined)?.id).toBe("supervised");
});

it("puts a planning chat in the engine's planning mode where it has one", () => {
  expect(resolveEngineMode(claude, "accept-edits", true)?.id).toBe("plan");
  expect(resolveEngineMode([claude[0]!], "auto", true)?.id).toBe("supervised");
  expect(resolveEngineMode([], "auto")).toBeUndefined();
});

it("starts a thread with nothing saved in Accept edits", () => {
  const unsaved = effectivePermissionMode(undefined, "");
  expect(resolveEngineMode(agy, unsaved)?.id).toBe("accept-edits");
  expect(resolveEngineMode(agy, DEFAULT_PERMISSION_MODE)?.id).toBe("accept-edits");
  expect(resolveEngineMode(claude, unsaved)?.id).toBe("accept-edits");
});

it("picks a mode with /permissions, by name or the next one", () => {
  const current: EngineModeOption | undefined = claude[1];
  expect(modeFromCommand("hello", claude, current)).toBeUndefined();
  expect(modeFromCommand("/permissions", claude, current)?.id).toBe("plan");
  expect(modeFromCommand("/permissions full access", claude, current)?.id).toBe("full-access");
  expect(modeFromCommand("/permissions supervised", claude, current)?.id).toBe("supervised");
  expect(modeFromCommand("/permissions yolo", claude, current)).toBeNull();
  expect(modeFromCommand("/permissions", claude, claude[3])?.id).toBe("supervised");
});
