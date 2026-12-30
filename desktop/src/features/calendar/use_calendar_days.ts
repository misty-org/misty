import { useEffect, useState } from "react";
import { serverNow, type DayString } from "@misty/ui";
import { startOfWeekDayString, toDayString } from "./calendar_grid_adapter";
import { useCalendarStore } from "./calendar_store";
import { rangeOf, type CalendarLook } from "./calendar_view";

/** The day the calendar is on, and the days its view draws around it, which it keeps read. */
export function useCalendarDays(look: CalendarLook, today?: DayString) {
  const storedDay = useCalendarStore((state) => state.day);
  const setRange = useCalendarStore((state) => state.setRange);
  const loadWeek = useCalendarStore((state) => state.loadWeek);
  const weekStart = useCalendarStore((state) => state.weekStart);
  const shownBefore = useCalendarStore((state) => Boolean(state.settings));
  // A range chosen before anything was read. Later the range only follows the day.
  const [explicitStart] = useState<DayString | null>(() =>
    shownBefore || weekStart === startOfWeekDayString() ? null : weekStart,
  );
  const day = storedDay ?? explicitStart ?? today ?? toDayString(new Date(serverNow()));
  const range = rangeOf(look, day);
  useEffect(() => {
    setRange(range.from, range.days);
    void loadWeek();
  }, [range.from, range.days, setRange, loadWeek]);
  return { day, range };
}
