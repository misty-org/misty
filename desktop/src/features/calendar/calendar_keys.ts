import type { KeyboardEvent } from "react";
import type { DayString } from "@misty/ui";
import { stepFrom, type CalendarLook } from "./calendar_view";

function typingIn(target: EventTarget | null) {
  return Boolean(
    (target as HTMLElement | null)?.closest?.(
      "input, textarea, select, [contenteditable='true'], [role='menu'], [role='dialog'], [role='alertdialog'], [role='listbox']",
    ),
  );
}

/** The calendar's keys: arrows and T move, D, W and M change the view, C adds and / searches. */
export function calendarKeys({
  go,
  look,
  day,
  today,
  onNew,
  onSearch,
  onClose,
}: {
  go(day: DayString, view?: Partial<CalendarLook>): void;
  look: CalendarLook;
  day: DayString;
  today: DayString;
  onNew(): void;
  onSearch(): void;
  /** Closes what is open. Left out when nothing is, so Escape is free for the page around it. */
  onClose?: () => void;
}) {
  return (event: KeyboardEvent) => {
    // An open menu or dialog has keys of its own, and React passes them up to here.
    if (!event.currentTarget.contains(event.target as Node)) return;
    if (event.defaultPrevented || typingIn(event.target)) return;
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    const actions: Record<string, (() => void) | undefined> = {
      Escape: onClose,
      ArrowLeft: () => go(stepFrom(look, day, -1)),
      ArrowRight: () => go(stepFrom(look, day, 1)),
      t: () => go(today),
      d: () => go(day, { view: "day" }),
      "1": () => go(day, { view: "day" }),
      w: () => go(day, { view: "week" }),
      "0": () => go(day, { view: "week" }),
      m: () => go(day, { view: "month" }),
      c: onNew,
      "/": onSearch,
    };
    const action = actions[event.key.length === 1 ? event.key.toLowerCase() : event.key];
    if (!action) return;
    event.preventDefault();
    action();
  };
}
