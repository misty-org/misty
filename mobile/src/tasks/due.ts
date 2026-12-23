import { dayDate, dayString, type DayString, type TaskDueTone } from "@misty/ui-native";

const daysTo = (day: DayString) =>
  Math.round((dayDate(day).getTime() - dayDate(dayString(new Date())).getTime()) / 86_400_000);

/** "Dec 5", with the year when it isn't this one. */
export function plainDay(day: DayString) {
  const date = dayDate(day);
  const year = date.getFullYear() === new Date().getFullYear() ? undefined : "numeric";
  return date.toLocaleDateString(undefined, { month: "short", day: "numeric", year });
}

/** When a task is due, in the words the desktop uses. */
export function dueWords(due: DayString, open: boolean) {
  const gap = daysTo(due);
  if (gap < 0 && open) return -gap >= 14 ? `${Math.floor(-gap / 7)}w overdue` : `${-gap}d overdue`;
  if (gap === 0) return "Today";
  if (gap === 1) return "Tomorrow";
  if (gap > 1 && gap <= 6) return `In ${gap} days`;
  return plainDay(due);
}

export function dueTone(due: DayString, open: boolean): TaskDueTone {
  const gap = daysTo(due);
  return !open || gap > 1 ? "later" : gap < 0 ? "overdue" : "soon";
}
