import type { ReactNode } from "react";
import type { TabSide } from "@/shell/docking_layout";
import { useWindowSpace } from "@/features/spaces";
import { PersonalSidebar } from "./PersonalSidebar";
import { useSpaceWindowStore, type WorkspaceView } from "@/features/app-windows";
import { cn, inwardSide, OverlaySideProvider, PaneFrame, Surface } from "@misty/ui";
import { useSpaceMentionCounting } from "./attention";
import { SpaceNavigator } from "./SpaceNavigator";
import { ModeSidebarHeader, TerminalSessions, WorkbenchViews } from "./ModeSidebar";
import type { ShellMode } from "./shell_modes";

export function WorkspaceSidebar(props: {
  position?: TabSide;
  hasRail?: boolean;
  spaceSwitcher?: ReactNode;
  footer?: ReactNode;
  mode: ShellMode;
  onOpen(view: WorkspaceView): void;
}) {
  const position = props.position ?? "left";
  const left = position === "left";
  const space = useWindowSpace();
  const noSpace = useSpaceWindowStore((state) => state.identity.spaceId === null);
  const home = noSpace || space?.is_personal;
  useSpaceMentionCounting();
  const workbench = props.mode === "workbench";
  return (
    <OverlaySideProvider value={inwardSide[position]}>
      <header
        data-tab-position={position}
        data-workbench-panel={workbench ? "" : undefined}
        className={cn(
          "misty-workspace-tabs flex min-h-0 w-full min-w-0 shrink-0 flex-col items-stretch",
          position === "right" && "order-2",
        )}
      >
        <PaneFrame
          className="@container/misty-sidebar flex min-h-0 flex-1 flex-col"
          joinedSide={left ? "right" : "left"}
          railSide={props.hasRail ? position : undefined}
        >
          <Surface
            tone="sidebar"
            className={cn(
              "flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden",
              left
                ? "border-r-[length:var(--hairline)] border-[var(--pane-edge)]"
                : "border-l-[length:var(--hairline)] border-[var(--pane-edge)]",
            )}
          >
            <ModeSidebarHeader spaceSwitcher={props.spaceSwitcher} workbench={workbench} />
            {props.mode === "terminal" ? (
              <TerminalSessions onOpen={props.onOpen} />
            ) : home && workbench ? (
              <WorkbenchViews onOpen={props.onOpen} />
            ) : home ? (
              <PersonalSidebar onOpen={props.onOpen} />
            ) : (
              <SpaceNavigator mode={props.mode} onOpen={props.onOpen} />
            )}
            {props.footer ? (
              <div className="flex flex-none flex-col gap-1.5 px-2 pb-2 empty:hidden">
                {props.footer}
              </div>
            ) : null}
          </Surface>
        </PaneFrame>
      </header>
    </OverlaySideProvider>
  );
}
