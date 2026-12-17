import { expect, it } from "vitest";
import { definitionById, validPreference } from "./device-preferences/registry";
import {
  editPreference,
  initialPreferencesState,
  migratePreferencesState,
} from "./device-preferences/setting_resolution";
import { defaultSnoozes, readThreadOptions } from "./thread_options";
import {
  indefiniteSnooze,
  isSnoozeList,
  pickThreadSnooze,
  threadSnoozeChoices,
} from "./thread_presets";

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
it("sorts by wake time, deduplicates to the minute, hides expired today times, and keeps indefinite available", () => {
  const sunday = new Date(2026, 0, 4, 15, 0, 45);
  const choices = threadSnoozeChoices(
    [...defaultSnoozes, { kind: "at", day: "today", time: "14:00" }],
    sunday,
  );
  expect(choices.map((c) => c.label)).toEqual([
    "Snooze 1 hour",
    "Snooze 3 hours",
    "Snooze until tomorrow",
    "Snooze indefinitely",
  ]);
  expect(threadSnoozeChoices([], sunday).map((c) => c.until)).toEqual([indefiniteSnooze]);
});
it("uses local calendar days, starts durations on selection and never rolls an expired fixed choice to tomorrow", () => {
  const monday = new Date(2026, 2, 2, 10, 10);
  const [duration, fixed, weekly] = threadSnoozeChoices(
    [
      { kind: "after", minutes: 1 },
      { kind: "at", day: "today", time: "13:00" },
      { kind: "at", day: "monday", time: "09:00" },
    ],
    monday,
  );
  const later = new Date(2026, 2, 2, 13, 0);
  expect(pickThreadSnooze(duration, later)).toBe(new Date(2026, 2, 2, 13, 1).toISOString());
  expect(pickThreadSnooze(fixed, later)).toBeUndefined();
  expect(pickThreadSnooze(weekly, later)).toBe(new Date(2026, 2, 9, 9).toISOString());
});
