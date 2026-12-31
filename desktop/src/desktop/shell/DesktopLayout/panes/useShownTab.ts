import { startTransition, useEffect, useState, type RefObject } from "react";
import { pageOfRoute, type WorkspaceView } from "@/features/app-windows";

/** The longest the page before may stay up while other updates keep the next one from drawing. */
const longestHold = 150;

const field = "input, textarea, [contenteditable='true']";

/** Whether `held` may stay up for the moment it takes to draw `next`. */
function holdsFor(held: WorkspaceView | undefined, next: WorkspaceView | undefined): boolean {
  if (!held || !next || held.placeholder || next.placeholder) return false;
  // Direct messages draw nothing once another tab is open.
  if (held.surfaceId === "chats") return false;
  return pageOfRoute(held.route) === pageOfRoute(next.route);
}

/**
 * The tab whose page a pane draws. It follows the open tab one step behind: a page can take long to
 * draw, so the tabs change at once and the page before stays up until the next one is ready.
 */
export function useShownTab(
  open: WorkspaceView | undefined,
  views: readonly WorkspaceView[],
  pane: RefObject<HTMLElement | null>,
): WorkspaceView | undefined {
  const [drawn, setDrawn] = useState(open?.id);
  const openId = open?.id;
  const before = drawn === openId ? undefined : views.find((view) => view.id === drawn);
  const holds = holdsFor(before, open);

  useEffect(() => {
    if (drawn === openId) return;
    if (!holds) {
      setDrawn(openId);
      return;
    }
    // What is typed from here on isn't meant for the page that is leaving.
    const focused = document.activeElement;
    if (focused instanceof HTMLElement && focused.matches(field) && pane.current?.contains(focused))
      focused.blur();
    startTransition(() => setDrawn(openId));
    const timer = window.setTimeout(() => setDrawn(openId), longestHold);
    return () => window.clearTimeout(timer);
  }, [drawn, holds, openId, pane]);

  return holds ? before : open;
}
