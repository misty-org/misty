import { dayDate, dayString } from "@misty-ui/shared/tasks";

const shortFormat = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" });
const yearFormat = new Intl.DateTimeFormat(undefined, {
  month: "short",
  day: "numeric",
  year: "numeric",
});
const fullFormat = new Intl.DateTimeFormat(undefined, {
  weekday: "long",
  month: "long",
  day: "numeric",
  year: "numeric",
});

export function today() {
  return dayString(new Date());
}

function daysBetween(from: string, to: string) {
  return Math.round((dayDate(to).getTime() - dayDate(from).getTime()) / 86_400_000);
}

export function plainDay(day: string) {
  const date = dayDate(day);
  return date.getFullYear() === new Date().getFullYear()
    ? shortFormat.format(date)
    : yearFormat.format(date);
}

export function fullDay(day: string) {
  return fullFormat.format(dayDate(day));
}

export function dueWords(due: string, closed = false) {
  const gap = daysBetween(today(), due);
  if (gap < 0 && !closed) {
    const late = -gap;
    return late >= 14 ? `${Math.floor(late / 7)}w overdue` : `${late}d overdue`;
  }
  if (gap === 0) return "Today";
  if (gap === 1) return "Tomorrow";
  if (gap > 1 && gap <= 6) return `In ${gap} days`;
  return plainDay(due);
}

export type DueState = "overdue" | "soon" | "later";

export function dueState(due: string | undefined, closed: boolean): DueState | undefined {
  if (!due || closed) return undefined;
  const gap = daysBetween(today(), due);
  if (gap < 0) return "overdue";
  if (gap <= 1) return "soon";
  return "later";
}
