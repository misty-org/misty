import type { DayString } from "@misty/ui";
import type { KeyPress } from "@/shared/hooks/use_unfocused_keys";
import { stepFrom, type CalendarLook } from "./calendar_view";

function typingIn(target: EventTarget | null) {
  return Boolean(
    (target as HTMLElement | null)?.closest?.(
      "input, textarea, select, [contenteditable='true'], [role='menu'], [role='dialog'], [role='alertdialog'], [role='listbox']",
    ),
  );
}

/** The calendar's keys: arrows and T move, D, W and M change the view, C adds, / and ⌘F search. */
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
  return (event: KeyPress) => {
    if (event.defaultPrevented || typingIn(event.target)) return;
    if (event.altKey) return;
    if (event.metaKey || event.ctrlKey) {
      if (event.shiftKey || event.key.toLowerCase() !== "f") return;
      event.preventDefault();
      onSearch();
      return;
    }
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
