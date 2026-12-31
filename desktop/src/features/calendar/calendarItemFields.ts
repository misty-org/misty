import {
  dayDate,
  type CalendarChange,
  type CalendarRange,
  type DayString,
} from "@misty-ui/desktop";
import {
  REMIND_AS_SET,
  type CalendarEventRecord,
  type CalendarItemKind,
  type CalendarRecurrence,
} from "@misty/work/calendar/calendarTypes";
import { wallTimeOf, wallTimeToIso } from "@misty/work/calendar/weekLayout";
import type { CreateCalendarEventInput, UpdateCalendarEventInput } from "./api/calendarApi";
import { shiftDayString } from "./calendarGridAdapter";

/** A calendar item as it is edited: its times as clocks in the calendar's own time zone. */
export type CalendarItemFields = {
  kind: CalendarItemKind;
  title: string;
  allDay: boolean;
  /** The day it starts, or is due. */
  day: DayString;
  /** The day it ends, the last one it covers when it takes whole days. */
  lastDay: DayString;
  /** "HH:MM" */
  start: string;
  end: string;
  due: string;
  recurrence: CalendarRecurrence;
  estimatedMinutes: number;
  link: string;
  location: string;
  note: string;
  /** A tag's number, or 0 for the color its kind has. */
  color: number;
  /** How long before it starts it is announced: 0 is never, `REMIND_AS_SET` as the settings say. */
  reminder: number;
};

const DAY = 24 * 60;

export function minutesOf(clock: string): number {
  const [hour = 0, minute = 0] = clock.split(":").map(Number);
  return hour * 60 + minute;
}

export function clockOf(minutes: number): string {
  const at = ((minutes % DAY) + DAY) % DAY;
  return `${String(Math.floor(at / 60)).padStart(2, "0")}:${String(at % 60).padStart(2, "0")}`;
}

export function daysBetween(from: DayString, to: DayString): number {
  return Math.round((dayDate(to).getTime() - dayDate(from).getTime()) / 86_400_000);
}

/** How long a timed item takes, in minutes. */
export function minutesLong(
  fields: Pick<CalendarItemFields, "day" | "lastDay" | "start" | "end">,
): number {
  return (
    daysBetween(fields.day, fields.lastDay) * DAY + minutesOf(fields.end) - minutesOf(fields.start)
  );
}

export function draftFields(
  day: DayString,
  startMinute: number | null,
  kind: CalendarItemKind = "work_session",
): CalendarItemFields {
  const start = startMinute ?? 10 * 60;
  return {
    kind,
    title: "",
    allDay: startMinute === null,
    day,
    lastDay: startMinute !== null && start + 60 >= DAY ? shiftDayString(day, 1) : day,
    start: clockOf(start),
    end: clockOf(start + 60),
    due: "17:00",
    recurrence: {},
    estimatedMinutes: 60,
    link: "",
    location: "",
    note: "",
    color: 0,
    reminder: REMIND_AS_SET,
  };
}

/** A new item over the hours or the days drawn for it. */
export function drawnFields(range: CalendarRange): CalendarItemFields {
  const { day, lastDay, startMinute, endMinute } = range;
  if (startMinute === undefined || endMinute === undefined) {
    return { ...draftFields(day, null, "event"), lastDay };
  }
  return {
    ...draftFields(day, startMinute),
    lastDay: endMinute === DAY ? shiftDayString(lastDay, 1) : lastDay,
    end: clockOf(endMinute),
  };
}

export function fieldsOf(record: CalendarEventRecord, timezone: string): CalendarItemFields {
  const startsAt = record.start_at ?? record.due_at ?? record.created_at;
  const starts = wallTimeOf(startsAt, timezone);
  // An all-day item ends at the midnight after its last day.
  const endsAt = record.end_at
    ? new Date(Date.parse(record.end_at) - (record.all_day ? 1 : 0)).toISOString()
    : startsAt;
  const ends = wallTimeOf(endsAt, timezone);
  return {
    kind: record.kind,
    title: record.title,
    allDay: record.all_day,
    day: starts.day as DayString,
    lastDay: (ends.day < starts.day ? starts.day : ends.day) as DayString,
    start: record.all_day ? "10:00" : starts.clock,
    end: record.all_day ? "11:00" : ends.clock,
    due: record.all_day ? "17:00" : starts.clock,
    recurrence: record.recurrence ?? {},
    estimatedMinutes: record.estimated_minutes || 60,
    link: record.link,
    location: record.location,
    note: record.note,
    color: record.color,
    reminder: record.reminder_minutes,
  };
}

/**
 * Settles the rest of a change: moving the start or the day carries the end along, an end at or
 * before the start is on the next day, and an item that stops taking whole days is on one day.
 */
export function changedFields(
  current: CalendarItemFields,
  patch: Partial<CalendarItemFields>,
): CalendarItemFields {
  const next = { ...current, ...patch };
  if (patch.day && !patch.lastDay) {
    next.lastDay = shiftDayString(patch.day, daysBetween(current.day, current.lastDay));
  }
  if (patch.day && !patch.recurrence) {
    // A rule with days of its own stays on them. The others go by the first day.
    const { freq, by_weekday, skip } = current.recurrence;
    if (skip && freq !== "daily" && !by_weekday?.length) {
      const by = daysBetween(current.day, patch.day);
      next.recurrence = { ...current.recurrence, skip: movedDays(skip, by) };
    }
  }
  // Another rule still leaves out the days, and the later ones, that were taken out of this one.
  if (patch.recurrence?.freq) {
    const { skip } = current.recurrence;
    const { until: end, ...rule } = patch.recurrence;
    const until = "until" in patch.recurrence ? end : current.recurrence.until;
    next.recurrence = {
      ...rule,
      ...(skip ? { skip } : {}),
      ...(until ? { until } : {}),
    };
  }
  if (next.lastDay < next.day) next.lastDay = next.day;
  if (patch.allDay === false) next.lastDay = next.day;
  if (next.allDay) return next;
  if (patch.start && !patch.end) {
    const ends = minutesOf(patch.start) + minutesLong(current);
    next.end = clockOf(ends);
    next.lastDay = shiftDayString(next.day, Math.floor(ends / DAY));
  }
  if (patch.end && daysBetween(next.day, next.lastDay) <= 1) {
    next.lastDay =
      minutesOf(patch.end) <= minutesOf(next.start) ? shiftDayString(next.day, 1) : next.day;
  }
  return next;
}

function movedDays(days: readonly string[], by: number): string[] {
  return days.map((day) => shiftDayString(day as DayString, by));
}

/** The days a repeat falls on, skips and ends on, moved along with its first day. */
function movedRepeat(rule: CalendarRecurrence, days: number): CalendarRecurrence {
  if (!days || !rule.freq) return rule;
  const next = { ...rule };
  if (rule.by_weekday?.length) {
    next.by_weekday = rule.by_weekday.map((day) => (((day + days) % 7) + 7) % 7);
  }
  if (rule.skip) next.skip = movedDays(rule.skip, days);
  if (rule.until && Number.isFinite(Date.parse(rule.until))) {
    next.until = new Date(Date.parse(rule.until) + days * DAY * 60_000).toISOString();
  }
  return next;
}

/** An item after a drag on the calendar. A repeating one moves with all its repeats. */
export function movedFields(
  fields: CalendarItemFields,
  change: CalendarChange,
): CalendarItemFields {
  const next = { ...fields };
  if (change.kind === "shift") {
    const timed = !fields.allDay && fields.kind !== "due_item";
    const starts = (timed ? minutesOf(fields.start) : 0) + change.startBy;
    const ends = (timed ? minutesOf(fields.end) : 0) + change.endBy;
    next.day = shiftDayString(fields.day, Math.floor(starts / DAY));
    next.lastDay = shiftDayString(fields.lastDay, Math.floor(ends / DAY));
    if (timed) {
      next.start = clockOf(starts);
      next.end = clockOf(ends);
    }
  } else {
    next.day = shiftDayString(fields.day, change.daysBy);
    next.allDay = change.kind === "all-day";
    if (change.kind === "all-day") {
      // One that ends at midnight doesn't reach into the day after.
      const over = fields.end === "00:00" && fields.lastDay > fields.day ? 1 : 0;
      next.lastDay = shiftDayString(next.day, daysBetween(fields.day, fields.lastDay) - over);
    } else {
      const ends = change.startMinute + 30;
      next.start = clockOf(change.startMinute);
      next.end = clockOf(ends);
      next.lastDay = shiftDayString(next.day, Math.floor(ends / DAY));
    }
  }
  next.recurrence = movedRepeat(fields.recurrence, daysBetween(fields.day, next.day));
  return next;
}

function scheduleOf(fields: CalendarItemFields, timezone: string) {
  if (fields.kind === "due_item") {
    return {
      start_at: null,
      end_at: null,
      due_at: wallTimeToIso(fields.day, fields.allDay ? "23:59" : fields.due, timezone),
      all_day: fields.allDay,
    };
  }
  return {
    start_at: wallTimeToIso(fields.day, fields.allDay ? "00:00" : fields.start, timezone),
    end_at: fields.allDay
      ? wallTimeToIso(shiftDayString(fields.lastDay, 1), "00:00", timezone)
      : wallTimeToIso(fields.lastDay, fields.end, timezone),
    due_at: null,
    all_day: fields.allDay,
  };
}

export function createInput(
  fields: CalendarItemFields,
  timezone: string,
): CreateCalendarEventInput {
  return {
    kind: fields.kind,
    title: fields.title.trim(),
    ...scheduleOf(fields, timezone),
    recurrence: fields.recurrence,
    estimated_minutes: fields.kind === "due_item" ? fields.estimatedMinutes : 0,
    link: fields.link.trim(),
    note: fields.note.trim(),
    ...(fields.location.trim() ? { location: fields.location.trim() } : {}),
    ...(fields.color ? { color: fields.color } : {}),
    ...(fields.reminder === REMIND_AS_SET ? {} : { reminder_minutes: fields.reminder }),
  };
}

/** Only what a change touched, so an edit never writes over something it didn't mean to. Saving adds the revision. */
export function updateInput(
  current: CalendarItemFields,
  next: CalendarItemFields,
  timezone: string,
): Omit<UpdateCalendarEventInput, "revision"> {
  const input: Omit<UpdateCalendarEventInput, "revision"> = {};
  if (next.title.trim() && next.title !== current.title) input.title = next.title.trim();
  const moved = (["allDay", "day", "lastDay", "start", "end", "due"] as const).some(
    (key) => next[key] !== current[key],
  );
  if (moved) Object.assign(input, scheduleOf(next, timezone));
  if (next.recurrence !== current.recurrence) input.recurrence = next.recurrence;
  if (next.estimatedMinutes !== current.estimatedMinutes)
    input.estimated_minutes = next.estimatedMinutes;
  if (next.link !== current.link) input.link = next.link.trim();
  if (next.note !== current.note) input.note = next.note.trim();
  if (next.location !== current.location) input.location = next.location.trim();
  if (next.color !== current.color) input.color = next.color;
  if (next.reminder !== current.reminder) input.reminder_minutes = next.reminder;
  return input;
}

export const repeatChoices = [
  { id: "none", label: "Does not repeat", recurrence: {} },
  { id: "daily", label: "Every day", recurrence: { freq: "daily", interval: 1 } },
  {
    id: "weekdays",
    label: "Every weekday",
    recurrence: { freq: "weekly", interval: 1, by_weekday: [1, 2, 3, 4, 5] },
  },
  { id: "weekly", label: "Every week", recurrence: { freq: "weekly", interval: 1 } },
  { id: "monthly", label: "Every month", recurrence: { freq: "monthly", interval: 1 } },
  { id: "yearly", label: "Every year", recurrence: { freq: "yearly", interval: 1 } },
] as const satisfies ReadonlyArray<{ id: string; label: string; recurrence: CalendarRecurrence }>;

/** Which of the choices a rule is, or "" for one made elsewhere, such as every other Tuesday. */
export function repeatChoiceOf(rule: CalendarRecurrence): string {
  if (!rule.freq) return "none";
  if ((rule.interval ?? 1) !== 1) return "";
  if (rule.freq !== "weekly") return rule.freq;
  const days = [...(rule.by_weekday ?? [])].sort((a, b) => a - b).join();
  return days === "1,2,3,4,5" ? "weekdays" : days.includes(",") ? "" : "weekly";
}

/** The days a rule falls on in a week: its own, or else the one its first day is on. */
export function repeatWeekdays(rule: CalendarRecurrence, first: DayString): number[] {
  return rule.by_weekday?.length ? rule.by_weekday : [dayDate(first).getDay()];
}

/** A copied item put down on a day, and at a minute when it is put among the hours. */
export function pastedFields(
  copied: readonly CalendarItemFields[],
  day: DayString,
  minute: number | null,
): CalendarItemFields[] {
  const at = (fields: CalendarItemFields) => (fields.allDay ? 0 : minutesOf(fields.start));
  const [first] = [...copied].sort((a, b) => a.day.localeCompare(b.day) || at(a) - at(b));
  if (!first) return [];
  const days = daysBetween(first.day, day) * DAY;
  const timed = !first.allDay && first.kind !== "due_item";
  const by = days + (timed && minute !== null ? minute - minutesOf(first.start) : 0);
  // What was copied together stays as far apart as it was.
  return copied.map((fields) => {
    const whole = fields.allDay || fields.kind === "due_item";
    const shift = whole ? days : by;
    return movedFields(fields, { id: "", kind: "shift", startBy: shift, endBy: shift });
  });
}

const weekdayFormat = new Intl.DateTimeFormat(undefined, { weekday: "short" });

export function repeatLabel(rule: CalendarRecurrence): string {
  const choice = repeatChoices.find((item) => item.id === repeatChoiceOf(rule));
  if (choice) return choice.id === "none" ? "Repeat" : choice.label;
  const every = rule.interval && rule.interval > 1 ? `Every ${rule.interval} ` : "Every ";
  const unit = { daily: "day", weekly: "week", monthly: "month", yearly: "year" }[
    rule.freq ?? "weekly"
  ];
  const days = (rule.by_weekday ?? [])
    .map((day) => weekdayFormat.format(new Date(2026, 1, 1 + day)))
    .join(", ");
  return `${every}${unit}${every === "Every " ? "" : "s"}${days ? ` on ${days}` : ""}`;
}
