import { describe, expect, it } from "vitest";
import {
  changedFields,
  createInput,
  draftFields,
  drawnFields,
  movedFields,
  updateInput,
} from "./calendar_item_fields";

const draft = { ...draftFields("2026-03-03", 10 * 60), title: "Focus" };

describe("calendar item fields", () => {
  it("takes the times typed as the calendar's, wherever this computer is", () => {
    expect(createInput(draft, "Asia/Tokyo")).toMatchObject({
      start_at: "2026-03-03T01:00:00.000Z",
      end_at: "2026-03-03T02:00:00.000Z",
    });
  });

  it("carries the end along with the start, over midnight too", () => {
    expect(changedFields(draft, { start: "23:30" })).toMatchObject({
      day: "2026-03-03",
      lastDay: "2026-03-04",
      end: "00:30",
    });
  });

  it("puts an end before the start on the next day", () => {
    expect(changedFields(draft, { end: "09:00" })).toMatchObject({ lastDay: "2026-03-04" });
  });

  it("ends an all-day item at the midnight after its last day", () => {
    expect(createInput(changedFields(draft, { allDay: true }), "UTC")).toMatchObject({
      all_day: true,
      start_at: "2026-03-03T00:00:00.000Z",
      end_at: "2026-03-04T00:00:00.000Z",
    });
  });

  it("moves an item with its length, and pulls one end alone", () => {
    const move = { id: "a", kind: "shift" as const, startBy: 1440 + 45, endBy: 1440 + 45 };
    expect(movedFields(draft, move)).toMatchObject({
      day: "2026-03-04",
      lastDay: "2026-03-04",
      start: "10:45",
      end: "11:45",
    });
    expect(movedFields(draft, { ...move, startBy: 0, endBy: 13 * 60 })).toMatchObject({
      start: "10:00",
      lastDay: "2026-03-04",
      end: "00:00",
    });
  });

  it("goes between the hours and whole days", () => {
    const whole = movedFields(draft, { id: "a", kind: "all-day", daysBy: 1 });
    expect(whole).toMatchObject({ allDay: true, day: "2026-03-04", lastDay: "2026-03-04" });
    expect(
      movedFields(whole, { id: "a", kind: "timed", daysBy: -1, startMinute: 9 * 60 }),
    ).toMatchObject({ allDay: false, day: "2026-03-03", start: "09:00", end: "09:30" });
  });

  it("moves the weekdays of a repeat along with it", () => {
    const repeating = {
      ...draft,
      recurrence: { freq: "weekly" as const, interval: 1, by_weekday: [2, 6] },
    };
    const moved = movedFields(repeating, { id: "a", kind: "shift", startBy: 1440, endBy: 1440 });
    expect(moved.recurrence.by_weekday).toEqual([3, 0]);
  });

  it("starts an item over the hours or days drawn for it", () => {
    expect(
      drawnFields({ day: "2026-03-03", lastDay: "2026-03-03", startMinute: 1380, endMinute: 1440 }),
    ).toMatchObject({ allDay: false, start: "23:00", end: "00:00", lastDay: "2026-03-04" });
    expect(drawnFields({ day: "2026-03-03", lastDay: "2026-03-05" })).toMatchObject({
      allDay: true,
      lastDay: "2026-03-05",
    });
  });

  it("sends only what a change touched", () => {
    expect(updateInput(draft, changedFields(draft, { note: "Bring notes" }), "UTC")).toEqual({
      note: "Bring notes",
    });
  });
});
