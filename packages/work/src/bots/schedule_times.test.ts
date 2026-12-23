import { describe, expect, it } from "vitest";
import { cronOf, timeOfCron, whenText } from "./schedule_times";

describe("schedule times", () => {
  it("reads back what was picked", () => {
    for (const time of [
      { every: "hour", hour: 9, minute: 15, day: 1 },
      { every: "day", hour: 7, minute: 0, day: 1 },
      { every: "weekdays", hour: 18, minute: 30, day: 1 },
      { every: "week", hour: 9, minute: 0, day: 5 },
    ] as const)
      expect(timeOfCron(cronOf(time))).toEqual(time);
  });

  it("shows a line it can't say in words as it is", () => {
    for (const cron of ["*/5 * * * *", "0 9 1 * *", "0 9 * * 1,3", "0 25 * * *"]) {
      expect(timeOfCron(cron)).toBeNull();
      expect(whenText(cron)).toBe(cron);
    }
  });
});
