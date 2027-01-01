import type { AutomationScheduleValue, AutomationWeekday } from "@misty-ui/desktop";
import {
  cronFromFriendly,
  friendlyFromCron,
  nextScheduleRuns,
  validateCron,
  type FriendlySchedule,
} from "@misty/agent-kit/bots/scheduleTimes";

/** By the number cron gives them. */
const weekdays: readonly AutomationWeekday[] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];

function formatHHMM(hour: number, minute: number): string {
  return `${String(hour).padStart(2, "0")}:${String(minute).padStart(2, "0")}`;
}

function parseHHMM(raw: string): { hour: number; minute: number } | null {
  const match = /^(\d{1,2}):(\d{2})$/.exec(raw.trim());
  if (!match) return null;
  const hour = Number(match[1]);
  const minute = Number(match[2]);
  if (!Number.isInteger(hour) || hour < 0 || hour > 23) return null;
  if (!Number.isInteger(minute) || minute < 0 || minute > 59) return null;
  return { hour, minute };
}

const usual: AutomationScheduleValue = {
  mode: "weekdays",
  intervalEvery: 30,
  intervalUnit: "minutes",
  time: "09:00",
  weekdays: ["mon", "tue", "wed", "thu", "fri"],
  dayOfMonth: 1,
  cron: "0 9 * * 1-5",
};

export function scheduleValueFromCron(cronExpr: string): AutomationScheduleValue {
  const friendly = friendlyFromCron(cronExpr);
  switch (friendly.kind) {
    case "every_minutes":
      return {
        ...usual,
        mode: "interval",
        intervalEvery: friendly.interval,
        intervalUnit: "minutes",
        cron: cronExpr,
      };
    case "every_hours":
      return {
        ...usual,
        mode: "interval",
        intervalEvery: friendly.interval,
        intervalUnit: "hours",
        cron: cronExpr,
      };
    case "daily":
      return {
        ...usual,
        mode: "daily",
        time: formatHHMM(friendly.hour, friendly.minute),
        cron: cronExpr,
      };
    case "weekdays":
      return {
        ...usual,
        mode: "weekdays",
        weekdays: friendly.days.map((d) => weekdays[d] ?? "mon"),
        time: formatHHMM(friendly.hour, friendly.minute),
        cron: cronExpr,
      };
    case "month_day":
      return {
        ...usual,
        mode: "monthly",
        dayOfMonth: friendly.dayOfMonth,
        time: formatHHMM(friendly.hour, friendly.minute),
        cron: cronExpr,
      };
    case "raw":
      return { ...usual, mode: "cron", cron: friendly.cron };
  }
}

export function cronFromScheduleValue(value: AutomationScheduleValue): {
  cron: string | null;
  error?: string;
} {
  if (value.mode === "interval") {
    const friendly: FriendlySchedule =
      value.intervalUnit === "minutes"
        ? { kind: "every_minutes", interval: Math.max(1, Math.min(59, value.intervalEvery)) }
        : {
            kind: "every_hours",
            interval: Math.max(1, Math.min(23, value.intervalEvery)),
            minute: 0,
          };
    return { cron: cronFromFriendly(friendly) };
  }
  if (value.mode === "cron") {
    const checked = validateCron(value.cron);
    return checked.valid ? { cron: checked.normalized } : { cron: null, error: checked.error };
  }
  const clock = parseHHMM(value.time);
  if (!clock) {
    return { cron: null, error: "Enter a 24-hour time such as 09:00." };
  }
  if (value.mode === "daily") {
    return { cron: cronFromFriendly({ kind: "daily", ...clock }) };
  }
  if (value.mode === "weekdays") {
    const days = value.weekdays.map((day) => weekdays.indexOf(day));
    if (days.length === 0) return { cron: null, error: "Pick at least one weekday." };
    return { cron: cronFromFriendly({ kind: "weekdays", days, ...clock }) };
  }
  return {
    cron: cronFromFriendly({ kind: "month_day", dayOfMonth: value.dayOfMonth, ...clock }),
  };
}

export function previewRunsForSchedule(
  value: AutomationScheduleValue,
  timezone: string,
): { nextRuns: string[]; error?: string } {
  const resolved = cronFromScheduleValue(value);
  if (!resolved.cron) return { nextRuns: [], error: resolved.error };
  try {
    const dates = nextScheduleRuns(resolved.cron, { count: 3, timezone });
    const fmt = new Intl.DateTimeFormat("en-US", {
      timeZone: timezone,
      weekday: "short",
      month: "short",
      day: "numeric",
      hour: "2-digit",
      minute: "2-digit",
    });
    return { nextRuns: dates.map((d) => fmt.format(d)) };
  } catch (err) {
    return {
      nextRuns: [],
      error: err instanceof Error ? err.message : "Invalid schedule.",
    };
  }
}

export function localTimezoneName(): string {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
  } catch {
    return "UTC";
  }
}
