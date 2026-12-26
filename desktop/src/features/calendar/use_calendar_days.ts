import { useEffect, useState } from "react";
import type { DayString } from "@misty/ui";
import { startOfWeekDayString, toDayString } from "./calendar_grid_adapter";
import { useCalendarStore } from "./calendar_store";
import { rangeOf, type CalendarLook } from "./calendar_view";

/** The day the calendar is on, and the days its view draws around it, which it keeps read. */
export function useCalendarDays(look: CalendarLook) {
  const storedDay = useCalendarStore((state) => state.day);
  const setRange = useCalendarStore((state) => state.setRange);
  const loadWeek = useCalendarStore((state) => state.loadWeek);
  const [firstDay] = useState<DayString>(() => {
    const { weekStart } = useCalendarStore.getState();
    return weekStart === startOfWeekDayString() ? toDayString(new Date()) : weekStart;
  });
  const day = storedDay ?? firstDay;
  const range = rangeOf(look, day);
  useEffect(() => {
    setRange(range.from, range.days);
    void loadWeek();
  }, [range.from, range.days, setRange, loadWeek]);
  return { day, range };
}
