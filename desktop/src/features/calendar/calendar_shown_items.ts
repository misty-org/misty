import { shiftDayString, type buildCalendarGridView } from "./calendar_grid_adapter";
import { minutesLong, minutesOf, type CalendarItemFields } from "./calendar_item_fields";
import type { CalendarLook } from "./calendar_view";

const DAY = 24 * 60;

/** Stands for a new item on the calendar while it is written. */
export const draftId = "draft";

/**
 * An item's block on the calendar: the occurrence that was pressed, the one nearest to it once the
 * item has moved, or else its first one.
 */
export function gridIdOf(
  { eventIdByGridId }: ReturnType<typeof buildCalendarGridView>,
  eventId: string,
  pressedId: string,
): string {
  if (eventIdByGridId[pressedId] === eventId) return pressedId;
  const ids = Object.keys(eventIdByGridId).filter((id) => eventIdByGridId[id] === eventId);
  const startOf = (id: string) => Date.parse(id.slice(eventId.length + 1));
  const pressed = pressedId.startsWith(`${eventId}:`) ? startOf(pressedId) : Number.NaN;
  if (Number.isFinite(pressed)) {
    const away = (id: string) => Math.abs(startOf(id) - pressed);
    ids.sort((a, b) => away(a) - away(b));
  }
  return ids[0] ?? "";
}

/** What the calendar draws: every item of the kinds that aren't hidden, and the new item being written. */
export function shownCalendarItems(
  grid: ReturnType<typeof buildCalendarGridView>,
  hidden: CalendarLook["hidden"],
  draft: CalendarItemFields | null,
) {
  const isHidden = (id: CalendarLook["hidden"][number]) => hidden.includes(id);
  const shownDue = grid.dueItems.filter((item) => {
    const task = grid.taskByDueId[item.id];
    return !isHidden(!task ? "due" : task.mine ? "tasks" : "others");
  });
  const shownEvents = isHidden("events") ? [] : [...grid.events];
  const shownAllDay = isHidden("events") ? [] : [...grid.allDayEvents];
  const shownSessions = grid.sessions.filter(
    (session) => !isHidden(session.actor === "bot" ? "bots" : "sessions"),
  );
  // A new item stands on the calendar while it is written.
  if (draft) {
    const title = draft.title || "New item";
    if (draft.kind === "due_item") {
      shownDue.push({ id: draftId, title, dueDay: draft.day });
    } else if (draft.allDay) {
      shownAllDay.push({ id: draftId, title, day: draft.day, lastDay: draft.lastDay });
    } else {
      const starts = minutesOf(draft.start);
      const ends = starts + minutesLong(draft);
      // One that runs past midnight has a part on each of its days.
      for (let from = 0; from < ends; from += DAY) {
        const timed = {
          id: draftId,
          title,
          day: shiftDayString(draft.day, from / DAY),
          startMinute: from ? 0 : starts,
          endMinute: Math.min(DAY, ends - from),
        };
        if (draft.kind === "event") shownEvents.push(timed);
        else shownSessions.push({ ...timed, actor: "owner" });
      }
    }
  }
  return {
    events: shownEvents,
    allDayEvents: shownAllDay,
    sessions: shownSessions,
    dueItems: shownDue,
  };
}
