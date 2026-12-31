import type { DayString } from "@misty-ui/desktop";

const DAY = 24 * 60;

/** A place on the calendar: a day, and the minute of it when it is among the hours. */
export type CalendarPlace = { day: DayString; minute: number | null };

/** The one of these elements the pointer is on, across or down. */
function under(elements: Iterable<HTMLElement>, at: number, axis: "x" | "y") {
  for (const element of elements) {
    const box = element.getBoundingClientRect();
    if (axis === "x" ? at >= box.left && at < box.right : at >= box.top && at < box.bottom)
      return element;
  }
  return undefined;
}

/**
 * The day and the half hour under the pointer on the calendar that is drawn in `root`, or null
 * when the pointer is beside its days.
 */
export function placeUnder(root: Element | null, x: number, y: number): CalendarPlace | null {
  const month = root?.querySelector('[data-slot="calendar-month-grid"]');
  if (month) {
    const week = under(month.querySelectorAll<HTMLElement>("[data-calendar-week]"), y, "y");
    const day = week && under(week.querySelectorAll<HTMLElement>("[data-calendar-column]"), x, "x");
    return day?.dataset.calendarColumn ? { day: day.dataset.calendarColumn, minute: null } : null;
  }
  const scroller = root?.querySelector('[data-slot="calendar-week-scroller"]');
  const strip = root?.querySelector('[data-slot="calendar-due-strip"]');
  const hours = root?.querySelector('[data-slot="calendar-hour-grid"]');
  if (!scroller || !strip || !hours) return null;
  const view = scroller.getBoundingClientRect();
  if (y < view.top || y > view.bottom) return null;
  const column = under(hours.querySelectorAll<HTMLElement>("[data-calendar-column]"), x, "x");
  const day = column?.dataset.calendarColumn;
  if (!day) return null;
  if (y < strip.getBoundingClientRect().bottom) return { day, minute: null };
  const box = hours.getBoundingClientRect();
  const minute = Math.floor((((y - box.top) / box.height) * DAY) / 30) * 30;
  return { day, minute: Math.max(0, Math.min(DAY - 30, minute)) };
}
