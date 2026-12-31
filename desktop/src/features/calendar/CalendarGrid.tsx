import type { ComponentProps } from "react";
import {
  CalendarMonthGrid,
  CalendarWeekGrid,
  ErrorState,
  PaneLoading,
  type DayString,
} from "@misty-ui/desktop";
import type { CalendarEventRecord } from "@misty/work/calendar/calendarTypes";
import type { CalendarGridViewData } from "./calendarGridAdapter";
import { repeatDayOf } from "./calendarRepeats";
import { useCalendarStore } from "./calendarStore";
import { stepFrom, type CalendarLook } from "./calendarView";

type SharedItems = Omit<
  ComponentProps<typeof CalendarMonthGrid>,
  "month" | "weekStart" | "weekNumbers"
> &
  Omit<ComponentProps<typeof CalendarWeekGrid>, "weekStart" | "days">;

/** The days themselves: a month of them, or the hours of a few. */
export function CalendarGrid({
  items,
  look,
  day,
  range,
  grid,
  onLook,
  onOpen,
  onGo,
  onComplete,
}: {
  /** What both views draw, and what pressing it does. */
  items: SharedItems & { timeZone: string };
  look: CalendarLook;
  day: DayString;
  range: { from: DayString; days: number };
  grid: CalendarGridViewData;
  onLook(change: Partial<CalendarLook>): void;
  onOpen(gridId: string): void;
  onGo(day: DayString): void;
  onComplete(item: CalendarEventRecord, completed: boolean, repeatDay: DayString | null): void;
}) {
  const events = useCalendarStore((state) => state.events);
  const settings = useCalendarStore((state) => state.settings);
  const loading = useCalendarStore((state) => state.loading);
  const error = useCalendarStore((state) => state.error);
  const loadWeek = useCalendarStore((state) => state.loadWeek);
  const openAttachedPage = useCalendarStore((state) => state.openAttachedPage);

  if (error)
    return (
      <ErrorState
        title="Calendar couldn't load"
        line={error}
        action={{ label: "Try again", onClick: () => void loadWeek() }}
      />
    );
  if (loading && events.length === 0 && !settings) return <PaneLoading label="Calendar" />;
  if (look.view === "month")
    return (
      <CalendarMonthGrid
        {...items}
        month={day}
        weekStart={look.weekStart}
        weekNumbers={look.weekNumbers}
      />
    );
  return (
    <CalendarWeekGrid
      {...items}
      label={range.days === 1 ? "Private calendar day" : "Private calendar week"}
      weekStart={range.from}
      days={range.days}
      usableHours={grid.usableHours}
      shadeHours={look.shadeHours}
      zones={look.zones}
      hourSize={look.hourSize}
      allDayFolded={look.allDayFolded}
      onAllDayFolded={(allDayFolded) => onLook({ allDayFolded })}
      showShortfalls={false}
      startHour={0}
      endHour={24}
      onToggleSessionComplete={(gridId, completed) => {
        const item = events.find((other) => other.id === grid.eventIdByGridId[gridId]);
        if (item) onComplete(item, completed, repeatDayOf(item, gridId, items.timeZone));
      }}
      onOpenAttachedPage={(page, session) => {
        onOpen(session.id);
        void openAttachedPage(page.id);
      }}
      onTurn={(direction) => onGo(stepFrom(look, day, direction))}
    />
  );
}
