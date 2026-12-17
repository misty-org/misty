// Adapted from T3 Code's client-runtime/state/threadSettled.ts
// (MIT © 2026 T3 Tools Inc., 3230a8a3).
import type { ThreadSnoozeSetting } from "@misty/ui";

const weekdays = ["sunday", "monday", "tuesday", "wednesday", "thursday", "friday", "saturday"];
export const indefiniteSnooze = "9999-12-31T23:59:59.000Z";

export function isSnoozeList(input: unknown): input is ThreadSnoozeSetting[] {
  if (!Array.isArray(input) || input.length > 8) return false;
  return input.every((item) => {
    if (!item || typeof item !== "object") return false;
    if (item.kind === "after")
      return Number.isInteger(item.minutes) && item.minutes >= 1 && item.minutes <= 30 * 24 * 60;
    return (
      item.kind === "at" &&
      (item.day === "today" || item.day === "tomorrow" || weekdays.includes(item.day)) &&
      typeof item.time === "string" &&
      /^([01]\d|2[0-3]):[0-5]\d$/.test(item.time)
    );
  });
}

type Choice = { id: string; label: string; until: string; hint: string; minutes?: number };
function durationLabel(minutes: number) {
  const [count, unit] =
    minutes % 1440 === 0
      ? [minutes / 1440, "day"]
      : minutes % 60 === 0
        ? [minutes / 60, "hour"]
        : [minutes, "minute"];
  return "Snooze " + count + " " + unit + (count === 1 ? "" : "s");
}
function resolve(setting: ThreadSnoozeSetting, now: Date): Choice | undefined {
  let label: string;
  let id: string;
  const wake = new Date(now);
  if (setting.kind === "after") {
    wake.setTime(now.getTime() + setting.minutes * 60_000);
    label = durationLabel(setting.minutes);
    id = "after:" + setting.minutes;
  } else {
    const days =
      setting.day === "today"
        ? 0
        : setting.day === "tomorrow"
          ? 1
          : (weekdays.indexOf(setting.day) - now.getDay() + 7) % 7 || 7;
    wake.setDate(wake.getDate() + days);
    const hour = Number(setting.time.slice(0, 2));
    wake.setHours(hour, Number(setting.time.slice(3)), 0, 0);
    if (wake.getTime() <= now.getTime()) return;
    const when =
      days === 0
        ? hour < 12
          ? "this morning"
          : hour < 17
            ? "this afternoon"
            : "this evening"
        : days === 1
          ? "tomorrow"
          : setting.day === "monday"
            ? "next week"
            : (days === 7 ? "next " : "") + wake.toLocaleDateString(undefined, { weekday: "long" });
    label = "Snooze until " + when;
    id = "at:" + setting.day + ":" + setting.time;
  }
  const hint = wake.toLocaleTimeString(undefined, {
    hour: "numeric",
    minute: "2-digit",
    ...(now.toDateString() === wake.toDateString() ? {} : { weekday: "short" }),
  });
  return {
    id,
    label,
    until: wake.toISOString(),
    hint,
    minutes: setting.kind === "after" ? setting.minutes : undefined,
  };
}

export function threadSnoozeChoices(presets: readonly ThreadSnoozeSetting[], now: Date) {
  const minute = (entry: Choice) => Math.floor(Date.parse(entry.until) / 60_000);
  const seen = new Set<number>();
  return presets
    .flatMap((setting) => resolve(setting, now) ?? [])
    .sort((left, right) => minute(left) - minute(right))
    .filter((entry) => {
      if (seen.has(minute(entry))) return false;
      seen.add(minute(entry));
      return true;
    })
    .concat({ id: "indefinite", label: "Snooze indefinitely", until: indefiniteSnooze, hint: "" });
}

// Durations start at selection; absolute times keep the date shown when the
// menu opened. A stale fixed option must never snooze for another day.
export function pickThreadSnooze(choice: Choice, now = new Date()) {
  if (choice.minutes) return new Date(now.getTime() + choice.minutes * 60_000).toISOString();
  return Date.parse(choice.until) > now.getTime() ? choice.until : undefined;
}
