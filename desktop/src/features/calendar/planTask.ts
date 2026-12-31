import { formatClock } from "@misty-ui/desktop";
import { wallTimeOf } from "@misty/work/calendar/weekLayout";
import { calendarAPI } from "./api/calendarApi";
import { minutesOf } from "./calendarItemFields";
import { useCalendarStore } from "./calendarStore";

const MINUTE = 60_000;
const DAY = 24 * 60 * MINUTE;
/** How long is planned for a task, and the least that is worth planning, in minutes. */
const planned = 60;
const least = 30;

/**
 * Puts time for a task in the calendar, in the first free hour of the owner's usable hours before
 * it is due. Says when it is, and how to take it back.
 */
export async function planTask(
  task: { id: string; title: string; due_on?: string },
  now = Date.now(),
): Promise<{ when: string; undo(): Promise<void> }> {
  const from = Math.ceil(now / (15 * MINUTE)) * 15 * MINUTE;
  const due = task.due_on ? new Date(`${task.due_on.slice(0, 10)}T23:59:59`).getTime() : 0;
  const ahead = due > from;
  const { slots, timezone } = await calendarAPI.availability({
    from: new Date(from).toISOString(),
    to: new Date(ahead ? due : from + 14 * DAY).toISOString(),
    minMinutes: least,
  });
  const slot = slots.find(({ minutes }) => minutes >= planned) ?? slots[0];
  if (!slot)
    throw new Error(
      ahead
        ? "There is no free time before it is due."
        : "There is no free time in the next two weeks.",
    );
  const start_at = new Date(slot.start_at).toISOString();
  const { undo } = await planTaskAt(task, start_at, Math.min(planned, slot.minutes));
  const { day, clock } = wallTimeOf(start_at, timezone);
  const date = new Date(`${day}T12:00:00`).toLocaleDateString(undefined, {
    weekday: "short",
    month: "short",
    day: "numeric",
  });
  return {
    when: `${date}, ${formatClock(minutesOf(clock))}`,
    undo,
  };
}

/** Puts time for a task in the calendar at a moment that was picked for it. */
export async function planTaskAt(
  task: { id: string; title: string },
  start_at: string,
  minutes = planned,
): Promise<{ undo(): Promise<void> }> {
  const { createEvent, trashEvent } = useCalendarStore.getState();
  const id = `cal_${crypto.randomUUID()}`;
  await createEvent({
    id,
    kind: "work_session",
    title: task.title,
    start_at,
    end_at: new Date(Date.parse(start_at) + minutes * MINUTE).toISOString(),
    linked_task_id: task.id,
  });
  return { undo: () => trashEvent(id) };
}
