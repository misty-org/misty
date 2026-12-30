import { useEffect } from "react";
import { create } from "zustand";
import { useStableCallback } from "@/shared/hooks/use_stable_callback";
import { useWorkspaceViewId } from "@/features/app-windows/tabs/WorkspaceViewRouteScope";
import { useWorkspaceStore } from "@/features/app-windows/tabs/use_workspace_store";
import { findDockLeaf } from "./dock_tree";

/** Back and forward inside one page. */
export interface PageTravel {
  canBack: boolean;
  canForward: boolean;
  go(delta: -1 | 1): void;
}

/**
 * What the open pages that keep their own place, such as Files, offer the window bar. Each is under
 * its own view, since the page of another Space can still be there out of sight.
 */
const useTravels = create<{ byView: Partial<Record<string, PageTravel>> }>(() => ({ byView: {} }));

/** Hands the window bar this page's back and forward for as long as the page is there. */
export function useReportPageTravel(travel: PageTravel) {
  const view = useWorkspaceViewId();
  const { canBack, canForward } = travel;
  const go = useStableCallback(travel.go);
  useEffect(() => {
    if (!view) return;
    const reported: PageTravel = { canBack, canForward, go };
    useTravels.setState(({ byView }) => ({ byView: { ...byView, [view]: reported } }));
    return () =>
      useTravels.setState(({ byView }) => {
        if (byView[view] !== reported) return { byView };
        const { [view]: _left, ...rest } = byView;
        return { byView: rest };
      });
  }, [canBack, canForward, go, view]);
}

/** Back and forward of the focused page, when it keeps its own place. */
export function useFocusedPageTravel(): PageTravel | undefined {
  const view = useWorkspaceStore(
    ({ layout }) => findDockLeaf(layout.root, layout.focusedPaneId ?? "")?.activeViewId,
  );
  return useTravels((state) => (view ? state.byView[view] : undefined));
}
