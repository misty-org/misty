import type { CalendarEventRecord, CalendarItemKind } from "@misty/core/calendar/calendarTypes";
import { wallTimeOf } from "@misty/core/calendar/weekLayout";
import { dayDate, type DayString } from "@misty-ui/mobile";

export const kindWords: Record<CalendarItemKind, string> = {
  work_session: "Work session",
  event: "Event",
  due_item: "Due item",
};

export const dayWords = (day: string) =>
  dayDate(day as DayString).toLocaleDateString(undefined, { weekday: "long", month: "long", day: "numeric" });

/** When something is, in the calendar's timezone: "Tuesday, March 3, 10:00 – 11:00". */
export function whenWords(event: CalendarEventRecord, timezone: string): string {
  const at = event.start_at ?? event.due_at;
  if (!at) return "Not scheduled";
  const start = wallTimeOf(at, timezone);
  if (event.all_day) return dayWords(start.day);
  if (event.kind === "due_item") return `Due ${dayWords(start.day)}, ${start.clock}`;
  const end = event.end_at ? wallTimeOf(event.end_at, timezone).clock : "";
  return `${dayWords(start.day)}, ${start.clock}${end ? ` – ${end}` : ""}`;
}

export const momentWords = (iso: string) =>
  new Date(iso).toLocaleString(undefined, { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit" });

export const repeatWords = { none: "Does not repeat", daily: "Daily", weekly: "Weekly", monthly: "Monthly", yearly: "Yearly" } as const;
export type Repeats = keyof typeof repeatWords;
