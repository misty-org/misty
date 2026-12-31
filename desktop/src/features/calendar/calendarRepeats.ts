import type { DayString } from "@misty-ui/desktop";
import type { CalendarEventRecord, CalendarRecurrence } from "@misty/work/calendar/calendarTypes";
import { wallTimeOf, wallTimeToIso } from "@misty/work/calendar/weekLayout";
import { shiftDayString } from "./calendarGridAdapter";
import { daysBetween, fieldsOf, type CalendarItemFields } from "./calendarItemFields";

/** How much of a repeating item a change is for. */
export type RepeatScope = "one" | "following" | "all";
/** What becomes an item of its own: one repeat, or it and every later one. */
export type SplitScope = Exclude<RepeatScope, "all">;

/** The day of the repeat a block on the calendar stands for, or null when its item doesn't repeat. */
export function repeatDayOf(
  item: CalendarEventRecord,
  gridId: string,
  timezone: string,
): DayString | null {
  if (!item.recurrence?.freq || !item.start_at) return null;
  // A block's id is its item's, then the moment it starts.
  const startsAt = gridId.startsWith(`${item.id}:`) ? gridId.slice(item.id.length + 1) : "";
  return Number.isFinite(Date.parse(startsAt))
    ? (wallTimeOf(startsAt, timezone).day as DayString)
    : null;
}

/** Whether every repeat is this one or a later one. */
export function isFirstRepeat(item: CalendarEventRecord, day: DayString, timezone: string) {
  return day <= fieldsOf(item, timezone).day;
}

/** What of a repeating item can become its own: from its first repeat on is all of it. */
export function splitScopesOf(
  item: CalendarEventRecord,
  day: DayString,
  timezone: string,
): SplitScope[] {
  return isFirstRepeat(item, day, timezone) ? ["one"] : ["one", "following"];
}

function withSkips(rule: CalendarRecurrence, days: readonly string[]): CalendarRecurrence {
  const { skip: _, ...rest } = rule;
  return days.length ? { ...rest, skip: [...days] } : rest;
}

/** What is left of a rule once one repeat, or it and every later one, is taken out. */
export function ruleWithout(
  rule: CalendarRecurrence,
  day: DayString,
  scope: SplitScope,
  timezone: string,
): CalendarRecurrence {
  const skipped = rule.skip ?? [];
  if (scope === "one") return withSkips(rule, [...new Set([...skipped, day])].sort());
  return {
    ...withSkips(
      rule,
      skipped.filter((other) => other < day),
    ),
    until: new Date(Date.parse(wallTimeToIso(day, "00:00", timezone)) - 1).toISOString(),
  };
}

/** What was taken out of a repeating item, as an item of its own on that day. */
export function splitFields(
  item: CalendarEventRecord,
  day: DayString,
  scope: SplitScope,
  timezone: string,
): CalendarItemFields {
  const all = fieldsOf(item, timezone);
  return {
    ...all,
    day,
    lastDay: shiftDayString(all.lastDay, daysBetween(all.day, day)),
    recurrence:
      scope === "one"
        ? {}
        : withSkips(
            all.recurrence,
            (all.recurrence.skip ?? []).filter((other) => other > day),
          ),
  };
}
