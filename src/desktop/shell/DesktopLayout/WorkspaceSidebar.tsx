import type { TabSide } from "@/shell/docking_layout";
import { useWindowSpace } from "@/features/spaces";
import { PersonalSidebar } from "./PersonalSidebar";
import { useSpaceWindowStore, type WorkspaceView } from "@/features/app-windows";
import { cn, inwardSide, OverlaySideProvider, PaneFrame, Surface } from "@misty/ui";
import { useSpaceMentionCounting } from "./attention";
import { SpaceNavigator } from "./SpaceNavigator";

export function WorkspaceSidebar(props: {
  position?: TabSide;
  hasRail?: boolean;
  onOpen(view: WorkspaceView): void;
}) {
  const position = props.position ?? "left";
  const left = position === "left";
  const space = useWindowSpace();
  const noSpace = useSpaceWindowStore((state) => state.identity.spaceId === null);
  const home = noSpace || space?.is_personal;
  useSpaceMentionCounting();
  return (
    <OverlaySideProvider value={inwardSide[position]}>
      <header
        data-tab-position={position}
        className={cn(
          "misty-workspace-tabs flex min-h-0 w-full min-w-0 shrink-0 flex-col items-stretch",
          position === "right" && "order-2",
        )}
      >
        <PaneFrame
          className={cn(
            "@container/misty-sidebar flex min-h-0 flex-1 flex-col",
            left
              ? cn(
                  "[--pane-seam-right:0px] [--pane-corner-top-right:0px] [--pane-corner-bottom-right:0px]",
                  props.hasRail
                    ? "[--pane-seam-left:1px] [--pane-corner-top-left:calc(var(--pane-radius,0.75rem)+var(--pane-seam-top,0px))] [--pane-corner-bottom-left:0px]"
                    : "[--pane-seam-left:0px] [--pane-corner-top-left:0px] [--pane-corner-bottom-left:0px]",
                )
              : cn(
                  "[--pane-seam-left:0px] [--pane-corner-top-left:0px] [--pane-corner-bottom-left:0px]",
                  props.hasRail
                    ? "[--pane-seam-right:1px] [--pane-corner-top-right:calc(var(--pane-radius,0.75rem)+var(--pane-seam-top,0px))] [--pane-corner-bottom-right:0px]"
                    : "[--pane-seam-right:0px] [--pane-corner-top-right:0px] [--pane-corner-bottom-right:0px]",
                ),
          )}
        >
          <Surface
            tone="sidebar"
            className={cn(
              "flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden px-3 pb-2",
              left
                ? "border-r-[length:var(--hairline)] border-[var(--pane-edge)]"
                : "border-l-[length:var(--hairline)] border-[var(--pane-edge)]",
            )}
          >
            {home ? (
              <PersonalSidebar onOpen={props.onOpen} />
            ) : (
              <SpaceNavigator onOpen={props.onOpen} />
            )}
          </Surface>
        </PaneFrame>
      </header>
    </OverlaySideProvider>
  );
}
