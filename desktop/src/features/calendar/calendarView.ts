import { useEffect, useMemo } from "react";
import {
  calendarHourSizes,
  createUiMemory,
  dayDate,
  dayString,
  setClockFormat,
  weekNumberOf,
  type CalendarHourSize,
  type ClockFormat,
  type DayString,
  type WeekStart,
} from "@misty-ui/desktop";
import { calendarKindIds, type CalendarKindId, type KindColors } from "./calendarKinds";
import { shiftDayString, startOfWeekDayString } from "./calendarGridAdapter";
import { useCalendarStore } from "./calendarStore";

export type CalendarView = "day" | "week" | "month" | "days";

/** How the owner left the calendar on this device. */
export type CalendarLook = {
  view: CalendarView;
  /** How many days the `days` view shows. */
  count: number;
  weekends: boolean;
  /** Shade the hours no work is planned in. */
  shadeHours: boolean;
  panel: boolean;
  hidden: ReadonlyArray<CalendarKindId>;
  /** The colors chosen for kinds of items, instead of the ones they come with. */
  colors: KindColors;
  weekStart: WeekStart;
  weekNumbers: boolean;
  /** How times are told: as this computer does, or to twelve or twenty-four hours. */
  clock: ClockFormat;
  /** Time zones shown beside the calendar's own. */
  zones: ReadonlyArray<string>;
  hourSize: CalendarHourSize;
  allDayFolded: boolean;
};

export const dayCounts = [2, 3, 4, 5, 6, 10, 14] as const;

export const weekStarts: ReadonlyArray<{ value: WeekStart; label: string }> = [
  { value: 1, label: "Monday" },
  { value: 0, label: "Sunday" },
  { value: 6, label: "Saturday" },
];
export const clocks: ReadonlyArray<{ value: ClockFormat; label: string }> = [
  { value: "auto", label: "As on this computer" },
  { value: "12", label: "1:00 PM" },
  { value: "24", label: "13:00" },
];
export const hourSizes: ReadonlyArray<{ value: CalendarHourSize; label: string }> = [
  { value: "small", label: "Small" },
  { value: "normal", label: "Normal" },
  { value: "large", label: "Large" },
  { value: "huge", label: "Extra large" },
];
/** How many time zones fit beside the calendar's own. */
export const mostZones = 3;

/** The next taller or shorter hour, or the same one at either end. */
export function nextHourSize(size: CalendarHourSize, by: 1 | -1): CalendarHourSize {
  return calendarHourSizes[calendarHourSizes.indexOf(size) + by] ?? size;
}

const defaults: CalendarLook = {
  view: "week",
  count: 3,
  weekends: true,
  shadeHours: false,
  panel: true,
  hidden: ["others"],
  colors: {},
  weekStart: 1,
  weekNumbers: false,
  clock: "auto",
  zones: [],
  hourSize: "normal",
  allDayFolded: false,
};

const isColor = (color: unknown) =>
  typeof color === "number" && Number.isInteger(color) && color >= 1 && color <= 7;

const looks = createUiMemory<CalendarLook>({
  scope: "calendar-look.v2",
  limit: 1,
  normalize: (stored) => {
    if (!stored || typeof stored !== "object") return undefined;
    const from = stored as Partial<CalendarLook>;
    const flag = (key: "weekends" | "shadeHours" | "panel" | "weekNumbers" | "allDayFolded") =>
      typeof from[key] === "boolean" ? from[key] : defaults[key];
    const oneOf = <Value>(
      choices: ReadonlyArray<{ value: Value }>,
      value: Value | undefined,
      other: Value,
    ) => choices.find((choice) => choice.value === value)?.value ?? other;
    return {
      view: ["day", "week", "month", "days"].includes(from.view ?? "") ? from.view! : "week",
      count: dayCounts.some((count) => count === from.count) ? from.count! : defaults.count,
      weekends: flag("weekends"),
      shadeHours: flag("shadeHours"),
      panel: flag("panel"),
      hidden: Array.isArray(from.hidden)
        ? calendarKindIds.filter((id) => from.hidden!.includes(id))
        : defaults.hidden,
      colors: Object.fromEntries(
        calendarKindIds.flatMap((id) => {
          const color = from.colors?.[id];
          return isColor(color) ? [[id, color]] : [];
        }),
      ),
      weekStart: oneOf(weekStarts, from.weekStart, defaults.weekStart),
      weekNumbers: flag("weekNumbers"),
      clock: oneOf(clocks, from.clock, defaults.clock),
      zones: Array.isArray(from.zones)
        ? from.zones.filter((zone) => typeof zone === "string").slice(0, mostZones)
        : defaults.zones,
      hourSize: oneOf(hourSizes, from.hourSize, defaults.hourSize),
      allDayFolded: flag("allDayFolded"),
    };
  },
});

/** The look, with the days each tab draws its own. A new tab starts with the last ones chosen. */
export function useCalendarLook() {
  const saved = looks.useEntry("look") ?? defaults;
  // Every time under this is written with it, so it is set before any of them draws.
  setClockFormat(saved.clock);
  const shape = useCalendarStore((state) => state.shape);
  const setShape = useCalendarStore((state) => state.setShape);
  const look: CalendarLook = useMemo(() => ({ ...saved, ...shape }), [saved, shape]);
  const { view, count } = look;
  useEffect(() => {
    if (!shape) setShape({ view, count });
  }, [shape, setShape, view, count]);
  const change = (patch: Partial<CalendarLook>) => {
    if (patch.view || patch.count)
      setShape({ view: patch.view ?? view, count: patch.count ?? count });
    looks.set("look", (current) => ({ ...(current ?? defaults), ...patch }));
  };
  return [look, change] as const;
}

/** The day a week starts on, for a date picker in the calendar. */
export const useCalendarWeekStart = () => (looks.useEntry("look") ?? defaults).weekStart;

/** The days a view draws around the day it is on. A month is its six whole weeks. */
export function rangeOf(look: Pick<CalendarLook, "view" | "count" | "weekStart">, day: DayString) {
  if (look.view === "day") return { from: day, days: 1 };
  if (look.view === "days") return { from: day, days: look.count };
  const date = dayDate(day);
  if (look.view === "week") return { from: startOfWeekDayString(date, look.weekStart), days: 7 };
  const first = new Date(date.getFullYear(), date.getMonth(), 1);
  return { from: startOfWeekDayString(first, look.weekStart), days: 42 };
}

const monthFormat = new Intl.DateTimeFormat(undefined, { month: "long", year: "numeric" });
const dayFormat = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" });

/** The month over the calendar, and what its tab says: the day itself while one day is shown. */
export function calendarTitles(
  look: Pick<CalendarLook, "view" | "weekStart" | "weekNumbers">,
  day: DayString,
  range: { from: DayString; days: number },
) {
  const lastDay = shiftDayString(range.from, range.days - 1);
  const titleDay =
    look.view === "week" && !(day >= range.from && day <= lastDay)
      ? shiftDayString(range.from, 3)
      : day;
  const title = monthFormat.format(dayDate(titleDay));
  // A month has a number at each of its weeks, and several days can be in two.
  const week =
    look.weekNumbers && (look.view === "week" || look.view === "day")
      ? `Week ${weekNumberOf(startOfWeekDayString(dayDate(range.from), look.weekStart))}`
      : "";
  return { title, week, tabTitle: look.view === "day" ? dayFormat.format(dayDate(day)) : title };
}

/** The day a step back or on lands on. */
export function stepFrom(
  look: Pick<CalendarLook, "view" | "count">,
  day: DayString,
  direction: 1 | -1,
): DayString {
  if (look.view === "month") {
    const date = dayDate(day);
    const last = new Date(date.getFullYear(), date.getMonth() + direction + 1, 0);
    return dayString(
      new Date(last.getFullYear(), last.getMonth(), Math.min(date.getDate(), last.getDate())),
    );
  }
  const step = look.view === "week" ? 7 : look.view === "days" ? look.count : 1;
  return shiftDayString(day, step * direction);
}
