import type { CalendarTone } from "@misty-ui/desktop";
import type { CalendarItemKind } from "@misty/work/calendar/calendarTypes";

export type CalendarKindId = "events" | "sessions" | "bots" | "due" | "tasks" | "others";

/** What the calendar draws, each kind in the color its blocks carry. `color` is a tag's number. */
export const calendarKinds: Record<CalendarKindId, { label: string; color: number }> = {
  events: { label: "Events", color: 4 },
  sessions: { label: "Work sessions", color: 2 },
  bots: { label: "Bot sessions", color: 3 },
  due: { label: "Due items", color: 7 },
  tasks: { label: "My tasks", color: 7 },
  others: { label: "Everyone's tasks", color: 7 },
};

/** The colors people gave their kinds of items, by a tag's number. */
export type KindColors = Partial<Record<CalendarKindId, number>>;

/** The color of a kind, as a tag's number. */
export const colorOfKind = (kind: CalendarKindId, colors: KindColors) =>
  colors[kind] ?? calendarKinds[kind].color;

const tones = ["gray", "green", "purple", "blue", "yellow", "red", "orange"] as const;

/** How a calendar draws a tag's number. */
export const toneOfColor = (color: number): CalendarTone => tones[color - 1] ?? "gray";

export const calendarKindIds = Object.keys(calendarKinds) as CalendarKindId[];

export function kindOf(kind: CalendarItemKind, bot: boolean): CalendarKindId {
  if (kind === "event") return "events";
  if (kind === "due_item") return "due";
  return bot ? "bots" : "sessions";
}
