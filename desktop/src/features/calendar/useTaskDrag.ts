import { useState, type PointerEvent, type RefObject } from "react";
import {
  useCalendarGesture,
  type CalendarPlacing,
  type CalendarTone,
  type DayString,
} from "@misty-ui/desktop";
import { wallTimeToIso } from "@misty/core/calendar/weekLayout";
import { placeUnder, type CalendarPlace } from "./calendarPoint";
import { shiftDayString } from "./calendarGridAdapter";
import { clockOf } from "./calendarItemFields";
import type { CalendarPageProps, CalendarTask } from "./calendarTasks";
import { failed } from "./CalendarSidePanel";
import { planTaskAt } from "./planTask";

const DAY = 24 * 60;
const HOUR = 60;
const dayFormat = new Intl.DateTimeFormat(undefined, {
  weekday: "short",
  month: "short",
  day: "numeric",
});
const dayWords = (day: DayString) => dayFormat.format(new Date(`${day}T12:00:00`));

/** The hour a task takes from where it is dropped, or the whole day it is due on. */
function rangeAt({ day, minute }: CalendarPlace) {
  if (minute === null) return { day, lastDay: day };
  const end = minute + HOUR;
  return {
    day,
    startMinute: minute,
    lastDay: end > DAY ? shiftDayString(day, 1) : day,
    endMinute: end > DAY ? end - DAY : end,
  };
}

/**
 * Dragging a task from the sidebar to the calendar. Dropped among the hours it gets an hour of
 * work there, and dropped on a day it is due that day.
 */
export function useTaskDrag({
  root,
  timezone,
  tone,
  onPlaceTask,
  onDone,
}: {
  /** What the calendar is drawn in. */
  root: RefObject<HTMLElement | null>;
  timezone: string;
  /** The color of the work it becomes. */
  tone: CalendarTone;
} & Pick<CalendarPageProps, "onPlaceTask" | "onDone">) {
  const follow = useCalendarGesture();
  const [placing, setPlacing] = useState<CalendarPlacing | null>(null);

  const drop = (task: CalendarTask, { day, minute }: CalendarPlace) => {
    if (minute === null) {
      onPlaceTask(task.id, { due: day }).then(
        () =>
          onDone(`${task.key} is due ${dayWords(day)}`, () =>
            onPlaceTask(task.id, { due: "", start: task.start }),
          ),
        failed,
      );
      return;
    }
    planTaskAt(task, wallTimeToIso(day, clockOf(minute), timezone)).then(
      ({ undo }) => onDone(`Planned ${task.key} for ${dayWords(day)}`, undo),
      failed,
    );
  };

  const drag = (press: PointerEvent<HTMLElement>, task: CalendarTask) => {
    let place: CalendarPlace | null = null;
    follow(press, {
      cursor: "move",
      onDrag: (x, y) => {
        const next = placeUnder(root.current, x, y);
        if (next?.day === place?.day && next?.minute === place?.minute) return;
        place = next;
        setPlacing(next && { title: task.title, tone, at: rangeAt(next) });
      },
      onEnd: (dropped) => {
        setPlacing(null);
        if (dropped && place) drop(task, place);
      },
    });
  };
  return { placing, drag };
}
