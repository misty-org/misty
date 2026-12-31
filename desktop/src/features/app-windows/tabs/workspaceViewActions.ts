import { pushPaneView } from "@/features/app-windows/panes/paneHistory";
import { layoutTabs, activateTab, mapLayoutViews } from "@/features/app-windows/panes/layoutTabs";
import { mapDockLeafForView } from "@/features/app-windows/panes/dockTree";
import type { StoreApi } from "zustand";
import type { WorkspaceStore } from "./useWorkspaceStore";

export function workspaceViewActions(
  set: StoreApi<WorkspaceStore>["setState"],
  get: () => WorkspaceStore,
): Pick<WorkspaceStore, "renameView" | "updateViewRoute"> {
  return {
    renameView: (tabId, title) => {
      const trimmed = title.trim();
      if (!trimmed) return;
      set((current) => ({
        layout: mapLayoutViews(current.layout, (tab) =>
          tab.id === tabId && tab.title !== trimmed ? { ...tab, title: trimmed } : tab,
        ),
      }));
    },
    updateViewRoute: (tabId, route, replace = false) => {
      const { layout } = get();
      const tabs = layoutTabs(layout).map((tab) => ({
        ...tab,
        root: mapDockLeafForView(tab.root, tabId, (pane) => {
          const view = pane.views.find((item) => item.id === tabId);
          return !view || view.route === route
            ? pane
            : pushPaneView(pane, { ...view, route, placeholder: false, fresh: false }, replace);
        }),
      }));
      set({ layout: activateTab({ ...layout, tabs }, layout.activeTabId ?? tabs[0].id) });
    },
  };
}
