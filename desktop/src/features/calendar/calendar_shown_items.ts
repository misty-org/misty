import type { buildCalendarGridView } from "./calendar_grid_adapter";
import { minutesLong, minutesOf, type CalendarItemFields } from "./calendar_item_fields";
import type { CalendarLook } from "./calendar_view";

export const spaceTaskPrefix = "space-task:";
/** Stands for a new item on the calendar while it is written. */
export const draftId = "draft";

/** An item's block on the calendar: the occurrence that was pressed, or else its first one. */
export function gridIdOf(
  { eventIdByGridId }: ReturnType<typeof buildCalendarGridView>,
  eventId: string,
  pressedId: string,
): string {
  if (eventIdByGridId[pressedId] === eventId) return pressedId;
  return Object.keys(eventIdByGridId).find((id) => eventIdByGridId[id] === eventId) ?? "";
}

/** What the calendar draws: every item of the kinds that aren't hidden, and the new item being written. */
export function shownCalendarItems(
  grid: ReturnType<typeof buildCalendarGridView>,
  hidden: CalendarLook["hidden"],
  draft: CalendarItemFields | null,
) {
  const isHidden = (id: CalendarLook["hidden"][number]) => hidden.includes(id);
  const shownDue = grid.dueItems.filter(
    (item) => !isHidden(item.id.startsWith(spaceTaskPrefix) ? "tasks" : "due"),
  );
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
      const startMinute = minutesOf(draft.start);
      const timed = {
        id: draftId,
        title,
        day: draft.day,
        startMinute,
        endMinute: Math.min(24 * 60, startMinute + minutesLong(draft)),
      };
      if (draft.kind === "event") shownEvents.push(timed);
      else shownSessions.push({ ...timed, actor: "owner" });
    }
  }
  return {
    events: shownEvents,
    allDayEvents: shownAllDay,
    sessions: shownSessions,
    dueItems: shownDue,
  };
}
