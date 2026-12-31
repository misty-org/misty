import type { CalendarTone } from "@misty-ui/desktop";
import { shiftDayString, type buildCalendarGridView } from "./calendarGridAdapter";
import { minutesLong, minutesOf, type CalendarItemFields } from "./calendarItemFields";
import { colorOfKind, kindOf, toneOfColor, type CalendarKindId } from "./calendarKinds";
import type { CalendarLook } from "./calendarView";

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
  { hidden, colors }: Pick<CalendarLook, "hidden" | "colors">,
  draft: CalendarItemFields | null,
) {
  /** Those of the kinds that aren't hidden, each in its own color or its kind's. */
  const shownOf = <Item extends { tone?: CalendarTone }>(
    items: readonly Item[],
    kindOfItem: (item: Item) => CalendarKindId,
  ) =>
    items.flatMap((item) => {
      const kind = kindOfItem(item);
      if (hidden.includes(kind)) return [];
      return [{ ...item, tone: item.tone ?? toneOfColor(colorOfKind(kind, colors)) }];
    });
  const shownDue = shownOf(grid.dueItems, (item) => {
    const task = grid.taskByDueId[item.id];
    return !task ? "due" : task.mine ? "tasks" : "others";
  });
  const shownEvents = shownOf(grid.events, () => "events");
  const shownAllDay = shownOf(grid.allDayEvents, () => "events");
  const shownSessions = shownOf(grid.sessions, (session) =>
    session.actor === "bot" ? "bots" : "sessions",
  );
  // A new item stands on the calendar while it is written.
  if (draft) {
    const title = draft.title || "New item";
    const tone = toneOfColor(draft.color || colorOfKind(kindOf(draft.kind, false), colors));
    if (draft.kind === "due_item") {
      shownDue.push({ id: draftId, title, tone, dueDay: draft.day });
    } else if (draft.allDay) {
      shownAllDay.push({ id: draftId, title, tone, day: draft.day, lastDay: draft.lastDay });
    } else {
      const starts = minutesOf(draft.start);
      const ends = starts + minutesLong(draft);
      // One that runs past midnight has a part on each of its days.
      for (let from = 0; from < ends; from += DAY) {
        const timed = {
          id: draftId,
          title,
          tone,
          place: draft.location,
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
