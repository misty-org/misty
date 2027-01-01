import { useRef } from "react";
import {
  layoutTabs,
  useWorkspaceStore,
  type WorkspaceDockNode,
  type WorkspaceLayout,
  type WorkspaceTab,
  type WorkspaceView,
} from "@app/windows";

/** Whether a view draws the same. When it was last used, and where it has been, aren't drawn. */
export function sameRenderedView(previous: WorkspaceView, next: WorkspaceView): boolean {
  if (previous === next) return true;
  const keys = Object.keys(next) as (keyof WorkspaceView)[];
  const placed = (view: WorkspaceView) => Object.keys(view).length - Number("history" in view);
  if (placed(next) !== placed(previous)) return false;
  return keys.every(
    (key) => key === "lastFocusedAt" || key === "history" || previous[key] === next[key],
  );
}

function sameTree(previous: WorkspaceDockNode, next: WorkspaceDockNode): boolean {
  if (previous === next) return true;
  if (previous.id !== next.id) return false;
  if (previous.type === "split" || next.type === "split")
    return (
      previous.type === "split" &&
      next.type === "split" &&
      previous.direction === next.direction &&
      sameTree(previous.first, next.first) &&
      sameTree(previous.second, next.second)
    );
  return (
    previous.activeViewId === next.activeViewId &&
    previous.views.length === next.views.length &&
    previous.views.every((view, index) => sameRenderedView(view, next.views[index]!))
  );
}

/** Whether a tab looks the same in the tab bar. */
export function sameBarTab(previous: WorkspaceTab, next: WorkspaceTab): boolean {
  return (
    previous === next ||
    (previous.id === next.id &&
      previous.title === next.title &&
      previous.focusedPaneId === next.focusedPaneId &&
      sameTree(previous.root, next.root))
  );
}

/** The window's tabs, the same array until one of them looks different. Opening one changes none. */
export function useBarTabs(): WorkspaceTab[] {
  const known = useRef<WorkspaceTab[]>([]);
  return useWorkspaceStore(({ layout }: { layout: WorkspaceLayout }) => {
    const next = layoutTabs(layout);
    const before = known.current;
    if (
      before.length === next.length &&
      before.every((tab, index) => sameBarTab(tab, next[index]!))
    )
      return before;
    return (known.current = next);
  });
}
