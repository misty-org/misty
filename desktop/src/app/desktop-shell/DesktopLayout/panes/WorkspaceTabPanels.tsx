import { type ReactNode } from "react";
import { useSidebarCollapsedStore } from "@app/shell/sidebarCollapsed";
import { layoutTabs, tabLabel } from "@app/windows";
import type { WorkspaceLayout, WorkspaceTab } from "@app/windows";
import { cn, PaneFrame } from "@misty-ui/desktop";
import { treeKeepsLayoutWhileHidden } from "./keptTabs";

export function WorkspaceTabPanels(props: {
  layout: WorkspaceLayout;
  away?: WorkspaceLayout[];
  renderTree(tab: WorkspaceTab, active: boolean): ReactNode;
  gridColumn?: number;
  sidebarSide?: "left" | "right";
  railOnly?: boolean;
}) {
  const { layout } = props;
  const sidebarCollapsed = useSidebarCollapsedStore((state) => state.collapsed);
  const showSidebar = !sidebarCollapsed && !props.railOnly;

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
        joinedSide={showSidebar ? props.sidebarSide : undefined}
        railSide={showSidebar ? undefined : props.sidebarSide}
        className={
          active || kept
            ? cn("relative flex min-h-0 min-w-0", active ? "z-[1]" : "invisible z-0")
            : "hidden"
        }
        role="tabpanel"
        style={{ gridColumn: props.gridColumn ?? 1, gridRow: 3 }}
        data-tab-kept={kept ? "" : undefined}
        data-workspace-shell-content={active ? "" : undefined}
        data-browser-corner-clip="seam"
        aria-label={tabLabel(tab)}
        aria-hidden={!active}
        inert={!active && !kept}
      >
        {/* A page left open keeps its scroll and its state, but takes no part in layout or drawing
            until it is back. Otherwise every switch would lay out all of them. It stays `visible`
            inside its hidden frame, as changing that would style everything in it again. */}
        <div
          className={cn(
            "visible relative z-[1] min-h-0 min-w-0 flex-1",
            kept && "[content-visibility:hidden]",
          )}
        >
          {props.renderTree(tab, active)}
        </div>
      </PaneFrame>
    );
  });
}
