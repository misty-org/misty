/** The start of a moment's day, where the person is. */
export const dayOf = (at: number) => new Date(at).setHours(0, 0, 0, 0);

/** The day over what happened on it: "Today", "Yesterday" or "Monday, December 3". */
export function dayName(at: number) {
  const day = dayOf(at);
  const today = dayOf(Date.now());
  if (day === today) return "Today";
  if (day === dayOf(today - 1)) return "Yesterday";
  return new Date(day).toLocaleDateString(undefined, {
    weekday: "long",
    month: "long",
    day: "numeric",
  });
}
