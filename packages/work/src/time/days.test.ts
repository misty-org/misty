import { afterEach, expect, it, vi } from "vitest";
import { dayName, dayOf } from "./days";

afterEach(() => vi.useRealTimers());

it("names today and yesterday by the person's own day", () => {
  vi.useFakeTimers({ now: new Date(2026, 11, 23, 0, 5) });
  expect(dayName(Date.now())).toBe("Today");
  expect(dayName(new Date(2026, 11, 22, 23, 59).getTime())).toBe("Yesterday");
  expect(dayName(new Date(2026, 11, 22, 0, 0).getTime())).toBe("Yesterday");
  expect(dayName(new Date(2026, 11, 21, 23, 59).getTime())).toContain("21");
});

it("starts a day at midnight", () => {
  expect(dayOf(new Date(2026, 11, 23, 15, 30).getTime())).toBe(new Date(2026, 11, 23).getTime());
});
