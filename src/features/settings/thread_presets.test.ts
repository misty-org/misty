import { expect, it } from "vitest";
import { definitionById, validPreference } from "./device-preferences/registry";
import {
  editPreference,
  initialPreferencesState,
  migratePreferencesState,
} from "./device-preferences/setting_resolution";
import { defaultSnoozes, readThreadOptions } from "./thread_options";
import { isSnoozeList } from "./thread_presets";

it("keeps automatic placement disabled until the reader opts in and validates saved values", () => {
  expect(readThreadOptions(undefined)).toEqual({
    days: 7,
    workingShelf: false,
    groupSections: false,
    autoSettle: false,
    limitSnooze: false,
    presets: defaultSnoozes,
  });
  const invalidDays = [0, -1, 91, 1.5, "3", NaN];
  for (const days of invalidDays)
    expect(validPreference(definitionById.get("app.threads.days")!, days)).toBe(false);
  expect(readThreadOptions({ auto_settle: "true", limit_snooze: 1, presets: "[]" })).toEqual({
    days: 7,
    workingShelf: false,
    groupSections: false,
    autoSettle: false,
    limitSnooze: false,
    presets: [],
  });
  const presets = JSON.stringify([{ kind: "after", minutes: 1 }]);
  const state = editPreference(initialPreferencesState({}), "app.threads.presets", presets);
  expect(migratePreferencesState(state, {})).toEqual(state);
  for (const choice of [
    { kind: "after", minutes: 0 },
    { kind: "after", minutes: 43201 },
    { kind: "at", day: "any", time: "09:00" },
    { kind: "at", day: "today", time: "24:00" },
    null,
  ]) {
    expect(
      validPreference(definitionById.get("app.threads.presets")!, JSON.stringify([choice])),
    ).toBe(false);
  }
  expect(isSnoozeList(Array(9).fill({ kind: "after", minutes: 10 }))).toBe(false);
});
