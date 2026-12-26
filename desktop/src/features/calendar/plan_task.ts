import { formatClock } from "@misty/ui";
import { wallTimeOf } from "@misty/work/calendar/week_layout";
import { calendarAPI } from "./api/calendar_api";
import { minutesOf } from "./calendar_item_fields";
import { useCalendarStore } from "./calendar_store";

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
  const start = Date.parse(slot.start_at);
  const start_at = new Date(start).toISOString();
  const id = `cal_${crypto.randomUUID()}`;
  await useCalendarStore.getState().createEvent({
    id,
    kind: "work_session",
    title: task.title,
    start_at,
    end_at: new Date(start + Math.min(planned, slot.minutes) * MINUTE).toISOString(),
    linked_task_id: task.id,
  });
  const { day, clock } = wallTimeOf(start_at, timezone);
  const date = new Date(`${day}T12:00:00`).toLocaleDateString(undefined, {
    weekday: "short",
    month: "short",
    day: "numeric",
  });
  return {
    when: `${date}, ${formatClock(minutesOf(clock))}`,
    undo: () => useCalendarStore.getState().trashEvent(id),
  };
}
