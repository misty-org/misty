import type { DayString } from "@misty-ui/desktop";
import type { KeyPress } from "@/shared/hooks/useUnfocusedKeys";
import { dayCounts, nextHourSize, stepFrom, type CalendarLook } from "./calendarView";

function typingIn(target: EventTarget | null) {
  return Boolean(
    (target as HTMLElement | null)?.closest?.(
      "input, textarea, select, [contenteditable='true'], [role='menu'], [role='dialog'], [role='alertdialog'], [role='listbox']",
    ),
  );
}

/** Text someone selected on the page, which copying is then for. */
const hasSelectedText = () => Boolean(window.getSelection()?.toString());

/**
 * The calendar's keys: arrows, T and . move, D, W, M and the numbers change the view, C adds, / and
 * ⌘F search, and the usual ones copy, paste and delete what is picked.
 */
export function calendarKeys({
  go,
  look,
  day,
  today,
  onLook,
  onNew,
  onSearch,
  onGoToDate,
  onToggleSidebar,
  onShortcuts,
  onClose,
  items,
}: {
  go(day: DayString, view?: Partial<CalendarLook>): void;
  look: CalendarLook;
  day: DayString;
  today: DayString;
  onLook(change: Partial<CalendarLook>): void;
  onNew(): void;
  onSearch(): void;
  onGoToDate(): void;
  onToggleSidebar?: () => void;
  onShortcuts(): void;
  /** Closes what is open. Left out when nothing is, so Escape is free for the page around it. */
  onClose?: () => void;
  /** What can be done to the items that are picked, or to the open one. Left out when it can't. */
  items: {
    copy?: () => void;
    cut?: () => void;
    paste?: () => void;
    duplicate?: () => void;
    remove?: () => void;
  };
}) {
  return (event: KeyPress) => {
    if (event.defaultPrevented || typingIn(event.target)) return;
    if (event.altKey) return;
    const run = (action?: () => void) => {
      if (!action) return;
      event.preventDefault();
      action();
    };
    const letter = event.key.toLowerCase();
    if (event.metaKey || event.ctrlKey) {
      if (event.shiftKey) return;
      if (letter === "f") run(onSearch);
      else if (letter === "c" && !hasSelectedText()) run(items.copy);
      else if (letter === "x") run(items.cut);
      else if (letter === "v") run(items.paste);
      else if (letter === "d") run(items.duplicate);
      return;
    }
    const taller = () => onLook({ hourSize: nextHourSize(look.hourSize, 1) });
    const shorter = () => onLook({ hourSize: nextHourSize(look.hourSize, -1) });
    const actions: Record<string, (() => void) | undefined> = {
      Escape: onClose,
      Delete: items.remove,
      Backspace: items.remove,
      ArrowLeft: () => go(stepFrom(look, day, -1)),
      ArrowRight: () => go(stepFrom(look, day, 1)),
      t: () => go(today),
      ".": onGoToDate,
      d: () => go(day, { view: "day" }),
      "1": () => go(day, { view: "day" }),
      w: () => go(day, { view: "week" }),
      "0": () => go(day, { view: "week" }),
      m: () => go(day, { view: "month" }),
      "+": taller,
      "=": taller,
      "-": shorter,
      c: onNew,
      "/": onSearch,
      "?": onShortcuts,
      "`": onToggleSidebar,
    };
    const count = dayCounts.find((each) => String(each) === event.key);
    run(
      count
        ? () => go(day, { view: "days", count })
        : actions[event.key.length === 1 ? letter : event.key],
    );
  };
}
