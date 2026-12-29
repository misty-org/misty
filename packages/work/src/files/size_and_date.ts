export type SizeFilter = "any" | "small" | "medium" | "large" | "huge";
export type DateFilter = "any" | "today" | "week" | "month" | "year";

export const sizeOptions: { value: SizeFilter; label: string }[] = [
  { value: "any", label: "Any size" },
  { value: "small", label: "Under 1 MB" },
  { value: "medium", label: "1 MB to 100 MB" },
  { value: "large", label: "100 MB to 1 GB" },
  { value: "huge", label: "Over 1 GB" },
];

export const dateOptions: { value: DateFilter; label: string }[] = [
  { value: "any", label: "Any time" },
  { value: "today", label: "Today" },
  { value: "week", label: "Past 7 days" },
  { value: "month", label: "Past 30 days" },
  { value: "year", label: "Past year" },
];

const MB = 1024 * 1024;
const DAY = 24 * 60 * 60 * 1000;

/** The smallest size that passes, and the first one that is too large. */
export function sizeRange(size: SizeFilter): [from?: number, below?: number] {
  if (size === "small") return [undefined, MB];
  if (size === "medium") return [MB, 100 * MB];
  if (size === "large") return [100 * MB, 1024 * MB];
  return size === "huge" ? [1024 * MB] : [];
}

/** A folder has no size of its own, so none passes once a size is chosen. */
export function sizePasses(item: { size: number; folder: boolean }, size: SizeFilter) {
  if (size === "any") return true;
  const [from = 0, below = Infinity] = sizeRange(size);
  return !item.folder && item.size >= from && item.size < below;
}

/** The first moment that passes, or nothing when any does. */
export function changedAfter(date: DateFilter, now: number) {
  if (date === "any") return undefined;
  if (date === "today") return new Date(now).setHours(0, 0, 0, 0);
  return now - (date === "week" ? 7 : date === "month" ? 30 : 365) * DAY;
}

export const datePasses = (changedAt: number, date: DateFilter, now: number) =>
  changedAt >= (changedAfter(date, now) ?? -Infinity);
