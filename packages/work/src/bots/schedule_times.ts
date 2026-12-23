/** How often a schedule runs, for picking it without writing cron. */
export type ScheduleEvery = "hour" | "day" | "weekdays" | "week";

export interface ScheduleTime {
  every: ScheduleEvery;
  hour: number;
  minute: number;
  /** For `week`: 0 is Sunday. */
  day: number;
}

export const WEEK_DAYS = [
  "Sunday",
  "Monday",
  "Tuesday",
  "Wednesday",
  "Thursday",
  "Friday",
  "Saturday",
] as const;

export function cronOf({ every, hour, minute, day }: ScheduleTime): string {
  if (every === "hour") return `${minute} * * * *`;
  const days = every === "weekdays" ? "1-5" : every === "week" ? String(day) : "*";
  return `${minute} ${hour} * * ${days}`;
}

const numberIn = (text: string | undefined, most: number) => {
  const value = Number(text);
  return text && /^\d{1,2}$/.test(text) && value <= most ? value : undefined;
};

/** Reads a cron line as a picked time, or null when it says more than that. */
export function timeOfCron(cron: string): ScheduleTime | null {
  const [minutes, hours, monthDay, month, weekDay, ...rest] = cron.trim().split(/\s+/);
  const minute = numberIn(minutes, 59);
  if (minute === undefined || monthDay !== "*" || month !== "*" || rest.length) return null;
  if (hours === "*") return weekDay === "*" ? { every: "hour", hour: 9, minute, day: 1 } : null;
  const hour = numberIn(hours, 23);
  if (hour === undefined) return null;
  if (weekDay === "*") return { every: "day", hour, minute, day: 1 };
  if (weekDay === "1-5") return { every: "weekdays", hour, minute, day: 1 };
  const day = numberIn(weekDay, 7);
  return day === undefined ? null : { every: "week", hour, minute, day: day % 7 };
}

const clock = (hour: number, minute: number) =>
  new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" }).format(
    new Date(2024, 0, 1, hour, minute),
  );

/** A schedule's time in words. A cron line that says more than a picked time is shown as it is. */
export function whenText(cron: string): string {
  const time = timeOfCron(cron);
  if (!time) return cron;
  const at = clock(time.hour, time.minute);
  switch (time.every) {
    case "hour":
      return time.minute ? `Every hour at ${time.minute} past` : "Every hour";
    case "day":
      return `Every day at ${at}`;
    case "weekdays":
      return `Weekdays at ${at}`;
    case "week":
      return `${WEEK_DAYS[time.day]}s at ${at}`;
  }
}
