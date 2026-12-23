const sameDay = (a: Date, b: Date) => a.toDateString() === b.toDateString();
const daysBack = (days: number) => {
  const date = new Date();
  date.setDate(date.getDate() - days);
  return date;
};

/** "3:45 PM", or as the phone is set to write it. */
export const clock = (at: number) => new Date(at).toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });

export const isSameDay = (a: number, b: number) => sameDay(new Date(a), new Date(b));

/** The day over the messages sent on it. */
export function dayName(at: number) {
  const date = new Date(at);
  if (sameDay(date, new Date())) return "Today";
  if (sameDay(date, daysBack(1))) return "Yesterday";
  return date.toLocaleDateString(undefined, { weekday: "long", month: "long", day: "numeric" });
}

/** When a chat last moved, short enough for the end of its row. */
export function shortTime(at: number) {
  const date = new Date(at);
  if (sameDay(date, new Date())) return clock(at);
  if (sameDay(date, daysBack(1))) return "Yesterday";
  if (at > daysBack(6).getTime()) return date.toLocaleDateString(undefined, { weekday: "short" });
  return date.toLocaleDateString(undefined, { month: "short", day: "numeric" });
}
