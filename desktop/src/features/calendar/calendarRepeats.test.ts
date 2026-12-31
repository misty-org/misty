import type { DayString } from "@misty-ui/desktop";
import type { CalendarEventRecord } from "@misty/work/calendar/calendarTypes";
import { expandRecurrences } from "@misty/work/calendar/weekLayout";
import { describe, expect, it } from "vitest";
import { createInput } from "./calendarItemFields";
import { isFirstRepeat, repeatDayOf, ruleWithout, splitFields } from "./calendarRepeats";

const timezone = "America/New_York";
const day = "2026-03-10" as DayString;

// Mondays and Tuesdays at 21:00 in New York, over the change of the clocks on March 8.
const practice = {
  id: "a",
  kind: "event",
  title: "Practice",
  start_at: "2026-03-03T02:00:00.000Z",
  end_at: "2026-03-03T03:00:00.000Z",
  due_at: null,
  all_day: false,
  recurrence: {
    freq: "weekly",
    interval: 1,
    by_weekday: [1, 2],
    skip: ["2026-03-03", "2026-03-17"],
  },
  link: "",
  note: "",
  estimated_minutes: 0,
  location: "",
  color: 0,
  reminder_minutes: -1,
  trashed_at: null,
  created_at: "2026-03-01T00:00:00.000Z",
} as unknown as CalendarEventRecord;

const daysOf = (item: CalendarEventRecord) =>
  expandRecurrences([item], "2026-03-01T05:00:00Z", "2026-03-20T04:00:00Z", timezone).map(
    (occurrence) =>
      repeatDayOf({ ...item, recurrence: practice.recurrence }, occurrence.occurrenceKey, timezone),
  );

describe("taking repeats out of an item", () => {
  it("takes one out and leaves the others", () => {
    const recurrence = ruleWithout(practice.recurrence, day, "one", timezone);
    expect(daysOf({ ...practice, recurrence })).toEqual(["2026-03-02", "2026-03-09", "2026-03-16"]);
    const own = createInput(splitFields(practice, day, "one", timezone), timezone);
    expect(own).toMatchObject({
      start_at: "2026-03-11T01:00:00.000Z",
      end_at: "2026-03-11T02:00:00.000Z",
      recurrence: {},
    });
  });

  it("splits it in two, with every repeat in one of them", () => {
    const recurrence = ruleWithout(practice.recurrence, day, "following", timezone);
    expect(daysOf({ ...practice, recurrence })).toEqual(["2026-03-02", "2026-03-09"]);
    const later = createInput(splitFields(practice, day, "following", timezone), timezone);
    expect(daysOf({ ...practice, ...later } as CalendarEventRecord)).toEqual([
      "2026-03-10",
      "2026-03-16",
    ]);
  });

  it("knows the first repeat", () => {
    expect(isFirstRepeat(practice, "2026-03-02" as DayString, timezone)).toBe(true);
    expect(isFirstRepeat(practice, day, timezone)).toBe(false);
  });
});
