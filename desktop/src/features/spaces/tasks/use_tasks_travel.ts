import { useEffect } from "react";
import { create } from "zustand";
import { useReportPageTravel, useWorkspaceViewId } from "@/features/app-windows";
import { sameScope, type TaskScope } from "./task_scope";
import type { TasksPageState } from "./use_tasks_page_state";

/** A list or page of Tasks, or the task that is open as a page over it. */
interface Spot {
  scope: TaskScope;
  pageId: string | null;
}
interface Trail {
  spots: Spot[];
  at: number;
}

/** How many places back and forward remember. */
const KEPT = 100;

/** Where the person has been in each open Tasks page, by its view and Space. */
const useTrails = create<{ byPage: Partial<Record<string, Trail>> }>(() => ({ byPage: {} }));

const setTrail = (page: string, change: (trail: Trail | undefined) => Trail) =>
  useTrails.setState(({ byPage }) => ({ byPage: { ...byPage, [page]: change(byPage[page]) } }));

/** The task a tab had open as a page, for when the person comes back to the tab. */
export const openPageIn = (tabId: string | null, place: string): string | null => {
  const trail = tabId ? useTrails.getState().byPage[`${tabId}:${place}`] : undefined;
  return trail?.spots[trail.at]?.pageId ?? null;
};

/** Back and forward between the lists, pages and tasks that were open, for the window bar. */
export function useTasksTravel(s: TasksPageState) {
  const { place, scope, pageId } = s;
  const page = `${useWorkspaceViewId() ?? ""}:${place}`;
  const trail = useTrails((state) => state.byPage[page]);
  useEffect(() => {
    setTrail(page, (now) => {
      const here: Spot = { scope, pageId };
      if (!now) return { spots: [here], at: 0 };
      const last = now.spots[now.at];
      if (last && last.pageId === pageId && sameScope(last.scope, scope)) return now;
      const spots = [...now.spots.slice(0, now.at + 1), here].slice(-KEPT);
      return { spots, at: spots.length - 1 };
    });
  }, [page, scope, pageId]);
  useReportPageTravel({
    canBack: Boolean(trail && trail.at > 0),
    canForward: Boolean(trail && trail.at < trail.spots.length - 1),
    go: (delta) => {
      if (!trail) return;
      const at = trail.at + delta;
      const to = trail.spots[at];
      if (!to) return;
      setTrail(page, () => ({ ...trail, at }));
      s.go(to.scope);
      s.setPageId(to.pageId);
    },
  });
}
