import type { TaskRecurrence } from "./task_types";

export type Frequency = TaskRecurrence["frequency"];

export const weekdayNames = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
export const units: Record<Frequency, [string, string]> = {
  daily: ["day", "days"],
  weekly: ["week", "weeks"],
  monthly: ["month", "months"],
  yearly: ["year", "years"],
};

export function recurrenceWords(rule: TaskRecurrence | undefined | null) {
  if (!rule) return "Doesn't repeat";
  const [one, many] = units[rule.frequency];
  const every =
    rule.interval === 1
      ? { daily: "Every day", weekly: "Every week", monthly: "Every month", yearly: "Every year" }[
          rule.frequency
        ]
      : `Every ${rule.interval} ${rule.interval === 1 ? one : many}`;
  if (rule.frequency === "weekly" && rule.weekdays?.length)
    return `${every} on ${rule.weekdays.map((day) => weekdayNames[day]).join(", ")}`;
  return every;
}

function zone() {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone;
  } catch {
    return undefined;
  }
}

export const everyFrequency = Object.keys(units) as Frequency[];

/** The rule a person set: every `interval` units, on `weekdays` when it is weekly, by this device's clock. */
export function repeatRule(
  frequency: Frequency,
  interval = 1,
  weekdays: number[] = [],
): TaskRecurrence {
  return {
    frequency,
    interval: Math.min(99, Math.max(1, interval || 1)),
    ...(frequency === "weekly" && weekdays.length ? { weekdays: [...weekdays].sort() } : {}),
    time_zone: zone(),
  };
}

/** Which row of the short list a rule is: one of the plain ones, or one of its own. */
export function repeatChoice(
  rule: TaskRecurrence | undefined | null,
): Frequency | "none" | "custom" {
  if (!rule) return "none";
  return rule.interval === 1 && !rule.weekdays?.length ? rule.frequency : "custom";
}
