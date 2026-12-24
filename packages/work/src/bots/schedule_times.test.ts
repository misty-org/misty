import { describe, expect, it } from "vitest";
import {
  cronFromFriendly,
  cronOf,
  friendlyFromCron,
  nextScheduleRuns,
  normalizeCron,
  timeOfCron,
  validateCron,
  whenText,
  type FriendlySchedule,
} from "./schedule_times";

describe("schedule_times cron <-> friendly conversion and validation", () => {
  it("normalizes @hourly, @daily, @midnight, @weekly, and @monthly macros", () => {
    expect(normalizeCron("@hourly")).toBe("0 * * * *");
    expect(normalizeCron("@daily")).toBe("0 0 * * *");
    expect(normalizeCron("@MIDNIGHT")).toBe("0 0 * * *");
    expect(normalizeCron("@weekly")).toBe("0 0 * * 0");
    expect(normalizeCron("@monthly")).toBe("0 0 1 * *");
  });

  it("round-trips every friendly UI schedule type cleanly", () => {
    const cases: FriendlySchedule[] = [
      { kind: "every_minutes", interval: 15 },
      { kind: "every_hours", interval: 4, minute: 30 },
      { kind: "daily", hour: 8, minute: 15 },
      { kind: "weekdays", days: [1, 3, 5], hour: 9, minute: 0 },
      { kind: "weekdays", days: [1, 2, 3, 4, 5], hour: 18, minute: 30 },
      { kind: "month_day", dayOfMonth: 15, hour: 7, minute: 45 },
    ];
    for (const schedule of cases) {
      const cron = cronFromFriendly(schedule);
      expect(validateCron(cron).valid).toBe(true);
      expect(friendlyFromCron(cron)).toEqual(schedule);
    }
    expect(whenText("*/15 * * * *")).toBe("Every 15 minutes");
    expect(whenText("30 */4 * * *")).toBe("Every 4 hours at :30");
    expect(whenText("0 9 * * 1,3,5")).toBe("Mon, Wed, Fri at 9:00 AM");
    expect(whenText("45 7 15 * *")).toBe("Day 15 of every month at 7:45 AM");
  });

  it("preserves legacy cronOf/timeOfCron compatibility", () => {
    for (const time of [
      { every: "hour", hour: 9, minute: 15, day: 1 },
      { every: "day", hour: 7, minute: 0, day: 1 },
      { every: "weekdays", hour: 18, minute: 30, day: 1 },
      { every: "week", hour: 9, minute: 0, day: 5 },
    ] as const) {
      expect(timeOfCron(cronOf(time))).toEqual(time);
    }
  });

  it("rejects impossible calendar dates and malformed cron expressions", () => {
    const invalid = [
      "0 9 31 2 *", // Feb 31
      "0 9 30 2 *", // Feb 30
      "0 9 31 4 *", // Apr 31
      "0 9 31 4,6,9,11 *", // 31st in only 30-day months
      "0 25 * * *", // hour > 23
      "60 9 * * *", // minute > 59
      "0 9 * * *", // valid control check removed below
    ].slice(0, -1);

    for (const expr of invalid) {
      const res = validateCron(expr);
      expect(res.valid, `expected ${expr} to be invalid`).toBe(false);
    }

    // Feb 29 IS valid (leap years!)
    expect(validateCron("0 9 29 2 *").valid).toBe(true);
  });

  it("computes accurate next-N preview times across timezones, DST transitions, and leap years", () => {
    // 1. Daily 09:00 in America/New_York across March 2026 spring-forward (2026-03-08)
    const nyRuns = nextScheduleRuns("0 9 * * *", {
      count: 3,
      timezone: "America/New_York",
      from: "2026-03-07T10:00:00Z", // 05:00 EST
    });
    expect(nyRuns.map((d) => d.toISOString())).toEqual([
      "2026-03-07T14:00:00.000Z", // 09:00 EST (UTC-5)
      "2026-03-08T13:00:00.000Z", // 09:00 EDT (UTC-4)
      "2026-03-09T13:00:00.000Z", // 09:00 EDT (UTC-4)
    ]);

    // 2. Non-existent local time 02:30 on DST spring-forward day (2026-03-08 in America/New_York) is skipped!
    const dstGapRuns = nextScheduleRuns("30 2 * * *", {
      count: 2,
      timezone: "America/New_York",
      from: "2026-03-07T08:00:00Z",
    });
    expect(dstGapRuns.map((d) => d.toISOString())).toEqual([
      "2026-03-09T06:30:00.000Z", // skips Mar 8 02:30 which doesn't exist
      "2026-03-10T06:30:00.000Z",
    ]);

    // 3. Leap day Feb 29 at 09:00 UTC
    const leapRuns = nextScheduleRuns("0 9 29 2 *", {
      count: 2,
      timezone: "UTC",
      from: "2026-01-01T00:00:00Z",
    });
    expect(leapRuns.map((d) => d.toISOString())).toEqual([
      "2028-02-29T09:00:00.000Z",
      "2032-02-29T09:00:00.000Z",
    ]);

    // 4. @weekly macro in Asia/Tokyo (UTC+9)
    const tokyoWeekly = nextScheduleRuns("@weekly", {
      count: 2,
      timezone: "Asia/Tokyo",
      from: "2026-12-23T00:00:00Z", // Wednesday
    });
    // Sunday Dec 27 00:00 JST = Dec 26 15:00 UTC
    expect(tokyoWeekly.map((d) => d.toISOString())).toEqual([
      "2026-12-26T15:00:00.000Z",
      "2027-01-02T15:00:00.000Z",
    ]);
  });
});
