import type { CalendarItemKind } from "@misty/work/calendar/calendar_types";

export type CalendarKindId = "events" | "sessions" | "bots" | "due" | "tasks";

/** What the calendar draws, each kind in the color its blocks carry. `color` is a tag's number. */
export const calendarKinds: Record<CalendarKindId, { label: string; color: number }> = {
  events: { label: "Events", color: 4 },
  sessions: { label: "Work sessions", color: 2 },
  bots: { label: "Bot sessions", color: 3 },
  due: { label: "Due items", color: 7 },
  tasks: { label: "Assigned tasks", color: 7 },
};

export const calendarKindIds = Object.keys(calendarKinds) as CalendarKindId[];

export function kindOf(kind: CalendarItemKind, bot: boolean): CalendarKindId {
  if (kind === "event") return "events";
  if (kind === "due_item") return "due";
  return bot ? "bots" : "sessions";
}
