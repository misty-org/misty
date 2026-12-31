import { useEffect, useRef } from "react";
import { isEditableShortcutTarget } from "@misty-ui/desktop";
import { useWorkspaceViewFocused } from "@/features/app-windows";

function fileAt(container: HTMLElement, rows: readonly HTMLElement[]): number {
  const view = container.getBoundingClientRect();
  const focused = rows.findIndex((row) => row.contains(document.activeElement));
  if (focused >= 0) {
    // The last files can't reach the top, so the one with the focus counts while it can be seen.
    const at = rows[focused]!.getBoundingClientRect();
    if (at.bottom > view.top && at.top < view.bottom) return focused;
  }
  let top = -1;
  for (const [index, row] of rows.entries()) {
    if (row.getBoundingClientRect().top > view.top + 1) break;
    top = index;
  }
  return top;
}

/** `[` and `]` go to the file before and after in the diff inside `ref`. */
export function useFileSteps() {
  const ref = useRef<HTMLDivElement>(null);
  const focused = useWorkspaceViewFocused();
  useEffect(() => {
    if (!focused) return;
    const step = (event: KeyboardEvent) => {
      if (event.key !== "[" && event.key !== "]") return;
      // On many keyboards these two are typed with AltGr, which some systems report as Control and Alt.
      const typed = event.getModifierState("AltGraph");
      if (event.defaultPrevented || event.isComposing || event.metaKey) return;
      if (event.ctrlKey && !typed) return;
      if (isEditableShortcutTarget(event.target)) return;
      if (document.querySelector('[role="dialog"], [role="alertdialog"], [role="menu"]')) return;
      const rows = [...(ref.current?.querySelectorAll<HTMLElement>("[data-diff-file]") ?? [])];
      const container = rows[0]?.parentElement;
      if (!container?.clientHeight) return;
      // The same keys do something else on some pages. While a diff is in view, it has them.
      event.preventDefault();
      event.stopImmediatePropagation();
      const next = rows[Math.max(0, fileAt(container, rows) + (event.key === "]" ? 1 : -1))];
      if (!next) return;
      container.scrollTop +=
        next.getBoundingClientRect().top - container.getBoundingClientRect().top;
      next.querySelector<HTMLElement>(".misty-diff-view-fold")?.focus({ preventScroll: true });
    };
    window.addEventListener("keydown", step, true);
    return () => window.removeEventListener("keydown", step, true);
  }, [focused]);
  return ref;
}
