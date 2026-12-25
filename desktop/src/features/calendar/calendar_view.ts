import { createUiMemory, dayDate, dayString, type DayString } from "@misty/ui";
import { calendarKindIds, type CalendarKindId } from "./calendar_kinds";
import { shiftDayString, startOfWeekDayString } from "./calendar_grid_adapter";

export type CalendarView = "day" | "week" | "month" | "days";

/** How the owner left the calendar on this device. */
export type CalendarLook = {
  view: CalendarView;
  /** How many days the `days` view shows. */
  count: number;
  weekends: boolean;
  /** Shade the hours no work is planned in. */
  shadeHours: boolean;
  sidebar: boolean;
  panel: boolean;
  hidden: ReadonlyArray<CalendarKindId>;
};

export const dayCounts = [2, 3, 4, 5, 6, 10, 14] as const;

const defaults: CalendarLook = {
  view: "week",
  count: 3,
  weekends: true,
  shadeHours: false,
  sidebar: true,
  panel: true,
  hidden: [],
};

const looks = createUiMemory<CalendarLook>({
  scope: "calendar-look",
  limit: 1,
  normalize: (stored) => {
    if (!stored || typeof stored !== "object") return undefined;
    const from = stored as Partial<CalendarLook>;
    const flag = (key: "weekends" | "shadeHours" | "sidebar" | "panel") =>
      typeof from[key] === "boolean" ? from[key] : defaults[key];
    return {
      view: ["day", "week", "month", "days"].includes(from.view ?? "") ? from.view! : "week",
      count: dayCounts.some((count) => count === from.count) ? from.count! : defaults.count,
      weekends: flag("weekends"),
      shadeHours: flag("shadeHours"),
      sidebar: flag("sidebar"),
      panel: flag("panel"),
      hidden: Array.isArray(from.hidden)
        ? calendarKindIds.filter((id) => from.hidden!.includes(id))
        : [],
    };
  },
});

export function useCalendarLook() {
  const look = looks.useEntry("look") ?? defaults;
  const change = (patch: Partial<CalendarLook>) =>
    looks.set("look", (current) => ({ ...(current ?? defaults), ...patch }));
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
