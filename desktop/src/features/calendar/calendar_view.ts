import { useEffect, useMemo } from "react";
import { createUiMemory, dayDate, dayString, type DayString } from "@misty/ui";
import { calendarKindIds, type CalendarKindId } from "./calendar_kinds";
import { shiftDayString, startOfWeekDayString } from "./calendar_grid_adapter";
import { useCalendarStore } from "./calendar_store";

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
};

export const dayCounts = [2, 3, 4, 5, 6, 10, 14] as const;

const defaults: CalendarLook = {
  view: "week",
  count: 3,
  weekends: true,
  shadeHours: false,
  panel: true,
  hidden: ["others"],
};

const looks = createUiMemory<CalendarLook>({
  scope: "calendar-look.v2",
  limit: 1,
  normalize: (stored) => {
    if (!stored || typeof stored !== "object") return undefined;
    const from = stored as Partial<CalendarLook>;
    const flag = (key: "weekends" | "shadeHours" | "panel") =>
      typeof from[key] === "boolean" ? from[key] : defaults[key];
    return {
      view: ["day", "week", "month", "days"].includes(from.view ?? "") ? from.view! : "week",
      count: dayCounts.some((count) => count === from.count) ? from.count! : defaults.count,
      weekends: flag("weekends"),
      shadeHours: flag("shadeHours"),
      panel: flag("panel"),
      hidden: Array.isArray(from.hidden)
        ? calendarKindIds.filter((id) => from.hidden!.includes(id))
        : defaults.hidden,
    };
  },
});

/** The look, with the days each tab draws its own. A new tab starts with the last ones chosen. */
export function useCalendarLook() {
  const saved = looks.useEntry("look") ?? defaults;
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

/** The days a view draws around the day it is on. A month is its six whole weeks. */
export function rangeOf(look: Pick<CalendarLook, "view" | "count">, day: DayString) {
  if (look.view === "day") return { from: day, days: 1 };
  if (look.view === "days") return { from: day, days: look.count };
  const date = dayDate(day);
  if (look.view === "week") return { from: startOfWeekDayString(date), days: 7 };
  const first = new Date(date.getFullYear(), date.getMonth(), 1);
  return { from: startOfWeekDayString(first), days: 42 };
}

const monthFormat = new Intl.DateTimeFormat(undefined, { month: "long", year: "numeric" });
const dayFormat = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" });

/** The month over the calendar, and what its tab says: the day itself while one day is shown. */
export function calendarTitles(
  look: Pick<CalendarLook, "view">,
  day: DayString,
  range: { from: DayString; days: number },
) {
  const lastDay = shiftDayString(range.from, range.days - 1);
  const titleDay =
    look.view === "week" && !(day >= range.from && day <= lastDay)
      ? shiftDayString(range.from, 3)
      : day;
  const title = monthFormat.format(dayDate(titleDay));
  return { title, tabTitle: look.view === "day" ? dayFormat.format(dayDate(day)) : title };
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
