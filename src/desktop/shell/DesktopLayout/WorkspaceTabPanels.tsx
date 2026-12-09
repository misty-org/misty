import { type ReactNode } from "react";
import { useSidebarCollapsedStore } from "@/shell/sidebar_collapsed";
import { layoutTabs, tabLabel } from "@/features/app-windows";
import type { WorkspaceLayout, WorkspaceTab } from "@/features/app-windows";
import { cn, PaneFrame } from "@misty/ui";
import { WorkspaceMistyDock } from "./WorkspaceMistyDock";
import { treeKeepsLayoutWhileHidden } from "./kept_tabs";

export function WorkspaceTabPanels(props: {
  layout: WorkspaceLayout;
  away?: WorkspaceLayout[];
  renderTree(tab: WorkspaceTab, active: boolean): ReactNode;
  gridColumn?: number;
  sidebarSide?: "left" | "right";
}) {
  const { layout } = props;
  const sidebarCollapsed = useSidebarCollapsedStore((state) => state.collapsed);
  const joinSidebar = !sidebarCollapsed && props.sidebarSide;

  const shown = layoutTabs(layout).map((tab) => ({ tab, elsewhere: false }));
  const running = (props.away ?? []).flatMap((aside) =>
    layoutTabs(aside).map((tab) => ({ tab, elsewhere: true })),
  );

  return [...shown, ...running].map(({ tab, elsewhere }) => {
    const active = !elsewhere && tab.id === layout.activeTabId;
    const kept = !active && !elsewhere && treeKeepsLayoutWhileHidden(tab.root);
    return (
      <PaneFrame
        key={tab.id}
        className={
          active || kept
            ? cn(
                "relative flex min-h-0 min-w-0",
                active ? "z-[1]" : "invisible z-0",
                joinSidebar === "left" &&
                  "[--pane-seam-left:0px] [--pane-corner-top-left:0px] [--pane-corner-bottom-left:0px]",
                joinSidebar === "right" &&
                  "[--pane-seam-right:0px] [--pane-corner-top-right:0px] [--pane-corner-bottom-right:0px]",
                sidebarCollapsed && props.sidebarSide === "left" && "[--pane-seam-left:var(--hairline)]",
                sidebarCollapsed &&
                  props.sidebarSide === "right" &&
                  "[--pane-seam-right:var(--hairline)]",
                "has-[>[data-misty-panel-dock=right]]:[&_[data-workspace-pane]]:rounded-r-xl",
              )
            : "hidden"
        }
        role="tabpanel"
        style={{ gridColumn: props.gridColumn ?? 1, gridRow: 3 }}
        data-tab-kept={kept ? "" : undefined}
        data-browser-corner-clip="seam"
        aria-label={tabLabel(tab)}
        aria-hidden={!active}
        inert={!active && !kept}
      >
        <div className="relative z-[1] min-h-0 min-w-0 flex-1">
          {props.renderTree(tab, active)}
        </div>
        {active ? <WorkspaceMistyDock /> : null}
      </PaneFrame>
    );
  });
}
