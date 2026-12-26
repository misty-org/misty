import { describe, expect, it } from "vitest";
import type { CalendarEventRecord, CalendarSettingsRecord } from "./calendar_types";
import {
  buildPhoneDayPlan,
  buildWeekGrid,
  computeCalendarShortfalls,
  computeUsableFreeSlots,
  expandRecurrences,
} from "./week_layout";

const utcSettings: CalendarSettingsRecord = {
  timezone: "UTC",
  usable_hours: [
    { day: 1, start: "09:00", end: "12:00" }, // Mon 3h
    { day: 2, start: "09:00", end: "12:00" }, // Tue 3h
    { day: 3, start: "09:00", end: "12:00" }, // Wed 3h
  ],
  max_session_minutes: 90,
  reminder_minutes_before: 15,
  updated_at: "2026-12-20T00:00:00Z",
};

function makeEvent(overrides: Partial<CalendarEventRecord>): CalendarEventRecord {
  return {
    id: "ev_1",
    kind: "event",
    title: "Event",
    start_at: null,
    end_at: null,
    due_at: null,
    all_day: false,
    recurrence: {},
    link: "",
    source_site: "",
    source_id: "",
    linked_due_id: "",
    linked_task_id: "",
    attached_page_id: "",
    estimated_minutes: 0,
    done_at: null,
    note: "",
    moved_note: "",
    unscheduled_reason: "",
    created_by_kind: "owner",
    created_by_bot_id: "",
    owner_touched_at: null,
    last_changed_by: "owner",
    reminder_sent_at: null,
    revision: 1,
    trashed_at: null,
    created_at: "2026-12-20T00:00:00Z",
    updated_at: "2026-12-20T00:00:00Z",
    ...overrides,
  };
}

describe("calendar week_layout", () => {
  it("expands daily, weekly (with by_weekday), and monthly (with month-end clamping) recurrences", () => {
    const events: CalendarEventRecord[] = [
      makeEvent({
        id: "ev_daily",
        title: "Standup",
        start_at: "2026-01-05T09:00:00Z",
        end_at: "2026-01-05T09:30:00Z",
        recurrence: { freq: "daily", interval: 2, until: "2026-01-09T23:59:59Z" },
      }),
      makeEvent({
        id: "ev_weekly",
        title: "Lecture",
        start_at: "2026-01-05T14:00:00Z", // Mon
        end_at: "2026-01-05T15:00:00Z",
        recurrence: { freq: "weekly", interval: 1, by_weekday: [1, 3, 5] }, // Mon/Wed/Fri
      }),
      makeEvent({
        id: "ev_monthly",
        title: "Rent",
        start_at: "2026-01-31T10:00:00Z",
        end_at: "2026-01-31T10:30:00Z",
        recurrence: { freq: "monthly", interval: 1 },
      }),
    ];

    const weekOccs = expandRecurrences(
      events,
      "2026-01-05T00:00:00Z",
      "2026-01-12T00:00:00Z",
      "UTC",
    );
    expect(weekOccs.filter((o) => o.event.id === "ev_daily").map((o) => o.startAt)).toEqual([
      "2026-01-05T09:00:00.000Z",
      "2026-01-07T09:00:00.000Z",
      "2026-01-09T09:00:00.000Z",
    ]);
    expect(weekOccs.filter((o) => o.event.id === "ev_weekly").map((o) => o.startAt)).toEqual([
      "2026-01-05T14:00:00.000Z",
      "2026-01-07T14:00:00.000Z",
      "2026-01-09T14:00:00.000Z",
    ]);

    const q1Monthly = expandRecurrences(
      [events[2]!],
      "2026-01-01T00:00:00Z",
      "2026-04-01T00:00:00Z",
      "UTC",
    );
    expect(q1Monthly.map((o) => o.startAt)).toEqual([
      "2026-01-31T10:00:00.000Z",
      "2026-02-28T10:00:00.000Z", // clamped to Feb 28 in non-leap year 2026
      "2026-03-31T10:00:00.000Z",
    ]);
  });

  it("leaves out the days a repeat skips, as they are in the calendar's time zone", () => {
    const standup = makeEvent({
      start_at: "2026-01-06T03:00:00Z", // Mon 22:00 in New York
      end_at: "2026-01-06T03:30:00Z",
      recurrence: { freq: "daily", interval: 1, skip: ["2026-01-06"] },
    });
    const days = expandRecurrences(
      [standup],
      "2026-01-05T05:00:00Z",
      "2026-01-09T05:00:00Z",
      "America/New_York",
    );
    expect(days.map((day) => day.startAt)).toEqual([
      "2026-01-06T03:00:00.000Z",
      "2026-01-08T03:00:00.000Z",
      "2026-01-09T03:00:00.000Z",
    ]);
  });

  it("builds a 7-day week grid with accurate overlap columns (touching vs transitive vs 3-way)", () => {
    // Mon 2026-12-21
    const events: CalendarEventRecord[] = [
      makeEvent({
        id: "a",
        title: "A",
        start_at: "2026-12-21T09:00:00Z",
        end_at: "2026-12-21T10:00:00Z",
      }),
      makeEvent({
        id: "b",
        title: "B (overlaps A and C)",
        start_at: "2026-12-21T09:30:00Z",
        end_at: "2026-12-21T10:30:00Z",
      }),
      makeEvent({
        id: "c",
        title: "C (touches A, overlaps B)",
        start_at: "2026-12-21T10:00:00Z",
        end_at: "2026-12-21T11:00:00Z",
      }),
      makeEvent({
        id: "d",
        title: "D (touches C only, separate cluster)",
        start_at: "2026-12-21T11:00:00Z",
        end_at: "2026-12-21T12:00:00Z",
      }),
      makeEvent({
        id: "allday",
        title: "Holiday",
        start_at: "2026-12-21T00:00:00Z",
        end_at: "2026-12-22T00:00:00Z",
        all_day: true,
      }),
    ];

    const grid = buildWeekGrid(events, "2026-12-21", "UTC");
    expect(grid.days).toHaveLength(7);
    expect(grid.weekStart).toBe("2026-12-21");
    expect(grid.weekEnd).toBe("2026-12-27");

    const mon = grid.days[0]!;
    expect(mon.allDay).toHaveLength(1);
    const byId = Object.fromEntries(mon.blocks.map((b) => [b.occurrence.event.id, b]));
    // A, B, C form one 2-column cluster (A & C reuse col 0, B in col 1); D is standalone 1-column!
    expect(byId.a).toMatchObject({ column: 0, columnCount: 2, startMinutes: 540, endMinutes: 600 });
    expect(byId.b).toMatchObject({ column: 1, columnCount: 2, startMinutes: 570, endMinutes: 630 });
    expect(byId.c).toMatchObject({ column: 0, columnCount: 2, startMinutes: 600, endMinutes: 660 });
    expect(byId.d).toMatchObject({ column: 0, columnCount: 1, startMinutes: 660, endMinutes: 720 });
  });

  it("computes usable-hours free slots subtracting busy events and detects EDF shortfalls", () => {
    // Mon 2026-12-21 (09:00-12:00 = 180m), Tue 2026-12-22 (09:00-12:00 = 180m)
    const events: CalendarEventRecord[] = [
      // Busy 10:00-11:00 on Mon -> leaves 09:00-10:00 (60m) + 11:00-12:00 (60m) = 120m free on Mon
      makeEvent({
        id: "busy_mon",
        kind: "event",
        title: "Class",
        start_at: "2026-12-21T10:00:00Z",
        end_at: "2026-12-21T11:00:00Z",
      }),
      // Linked 30m work session on Mon 09:00-09:30 for due_1 -> leaves 09:30-10:00 (30m) + 11:00-12:00 (60m) = 90m free on Mon
      makeEvent({
        id: "ws_1",
        kind: "work_session",
        title: "Essay outline",
        linked_due_id: "due_1",
        start_at: "2026-12-21T09:00:00Z",
        end_at: "2026-12-21T09:30:00Z",
      }),
      // Due Mon 12:00: needs 180m total, 30m already planned -> 150m needed, only 90m free -> 60m shortfall!
      makeEvent({
        id: "due_1",
        kind: "due_item",
        title: "History Essay",
        due_at: "2026-12-21T12:00:00Z",
        estimated_minutes: 180,
      }),
      // Due Tue 12:00: needs 120m, Tue has 180m free -> fits cleanly!
      makeEvent({
        id: "due_2",
        kind: "due_item",
        title: "Problem Set",
        due_at: "2026-12-22T12:00:00Z",
        estimated_minutes: 120,
      }),
      // Past-due item
      makeEvent({
        id: "due_past",
        kind: "due_item",
        title: "Overdue Lab",
        due_at: "2026-12-20T18:00:00Z",
        estimated_minutes: 45,
      }),
    ];

    const monSlots = computeUsableFreeSlots(
      events,
      utcSettings,
      "2026-12-21T00:00:00Z",
      "2026-12-22T00:00:00Z",
    );
    expect(monSlots.map((s) => `${s.startAt}->${s.endAt} (${s.minutes}m)`)).toEqual([
      "2026-12-21T09:30:00.000Z->2026-12-21T10:00:00.000Z (30m)",
      "2026-12-21T11:00:00.000Z->2026-12-21T12:00:00.000Z (60m)",
    ]);

    const shortfalls = computeCalendarShortfalls(events, utcSettings, "2026-12-21T08:00:00Z");
    expect(shortfalls).toEqual([
      {
        due_item_id: "due_past",
        title: "Overdue Lab",
        due_at: "2026-12-20T18:00:00Z",
        estimated_minutes: 45,
        planned_minutes: 0,
        missing_minutes: 45,
        reason: "Due time has already passed.",
      },
      {
        due_item_id: "due_1",
        title: "History Essay",
        due_at: "2026-12-21T12:00:00Z",
        estimated_minutes: 180,
        planned_minutes: 30,
        missing_minutes: 60,
        reason: "Only 90 usable minutes available before this deadline.",
      },
    ]);

    const dayPlan = buildPhoneDayPlan(events, utcSettings, "2026-12-21", "2026-12-21T08:00:00Z");
    expect(dayPlan.dayKey).toBe("2026-12-21");
    expect(dayPlan.dueItems.map((d) => d.id)).toEqual(["due_1"]);
    expect(dayPlan.freeSlots).toHaveLength(2);
    expect(dayPlan.shortfalls).toHaveLength(2);
  });
});
