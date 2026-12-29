import type { AutomationScheduleValue, AutomationWeekday } from "@misty/ui";
import {
  cronFromFriendly,
  friendlyFromCron,
  nextScheduleRuns,
  validateCron,
  type FriendlySchedule,
} from "@misty/work/bots/schedule_times";

const WEEKDAY_TO_NUM: Record<AutomationWeekday, number> = {
  sun: 0,
  mon: 1,
  tue: 2,
  wed: 3,
  thu: 4,
  fri: 5,
  sat: 6,
};

const NUM_TO_WEEKDAY: Record<number, AutomationWeekday> = {
  0: "sun",
  1: "mon",
  2: "tue",
  3: "wed",
  4: "thu",
  5: "fri",
  6: "sat",
};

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

export function defaultAutomationSchedule(): AutomationScheduleValue {
  return {
    mode: "weekdays",
    intervalEvery: 30,
    intervalUnit: "minutes",
    time: "09:00",
    weekdays: ["mon", "tue", "wed", "thu", "fri"],
    dayOfMonth: 1,
    cron: "0 9 * * 1-5",
  };
}

export function scheduleValueFromCron(cronExpr: string): AutomationScheduleValue {
  const base = defaultAutomationSchedule();
  const friendly = friendlyFromCron(cronExpr);
  switch (friendly.kind) {
    case "every_minutes":
      return {
        ...base,
        mode: "interval",
        intervalEvery: friendly.interval,
        intervalUnit: "minutes",
        cron: cronExpr,
      };
    case "every_hours":
      return {
        ...base,
        mode: "interval",
        intervalEvery: friendly.interval,
        intervalUnit: "hours",
        cron: cronExpr,
      };
    case "daily":
      return {
        ...base,
        mode: "daily",
        time: formatHHMM(friendly.hour, friendly.minute),
        cron: cronExpr,
      };
    case "weekdays":
      return {
        ...base,
        mode: "weekdays",
        weekdays: friendly.days.map((d) => NUM_TO_WEEKDAY[d] ?? "mon"),
        time: formatHHMM(friendly.hour, friendly.minute),
        cron: cronExpr,
      };
    case "month_day":
      return {
        ...base,
        mode: "monthly",
        dayOfMonth: friendly.dayOfMonth,
        time: formatHHMM(friendly.hour, friendly.minute),
        cron: cronExpr,
      };
    case "raw":
      return { ...base, mode: "cron", cron: friendly.cron };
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
    const days = value.weekdays.map((w) => WEEKDAY_TO_NUM[w]);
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

export function buildScriptDiffPatch(oldScript: string, newScript: string): string {
  const oldLines = oldScript ? oldScript.split("\n") : [];
  const newLines = newScript ? newScript.split("\n") : [];
  const body = [...oldLines.map((line) => `-${line}`), ...newLines.map((line) => `+${line}`)];
  return [
    "--- a/automation_script.sh",
    "+++ b/automation_script.sh",
    `@@ -1,${oldLines.length} +1,${newLines.length} @@`,
    ...body,
  ].join("\n");
}

export function localTimezoneName(): string {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
  } catch {
    return "UTC";
  }
}
