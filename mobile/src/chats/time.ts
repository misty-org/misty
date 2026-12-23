import { isSameDay } from "@misty/work/spaces/message_groups";

const daysBack = (days: number) => {
  const date = new Date();
  date.setDate(date.getDate() - days);
  return date.getTime();
};

/** "3:45 PM", or as the phone is set to write it. */
export const clock = (at: number) => new Date(at).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });

/** The day over the messages sent on it. */
export function dayName(at: number) {
  const date = new Date(at);
  if (isSameDay(at, Date.now())) return "Today";
  if (isSameDay(at, daysBack(1))) return "Yesterday";
  return date.toLocaleDateString(undefined, { weekday: "long", month: "long", day: "numeric" });
}

/** When a chat last moved, short enough for the end of its row. */
export function shortTime(at: number) {
  const date = new Date(at);
  if (isSameDay(at, Date.now())) return clock(at);
  if (isSameDay(at, daysBack(1))) return "Yesterday";
  if (at > daysBack(6)) return date.toLocaleDateString(undefined, { weekday: "short" });
  return date.toLocaleDateString(undefined, { month: "short", day: "numeric" });
}
