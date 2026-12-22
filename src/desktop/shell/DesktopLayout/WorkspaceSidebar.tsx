import { lazy, Suspense, type ReactNode } from "react";
import { MessagesSquare } from "lucide-react";
import type { TabSide } from "@/shell/docking_layout";
import { useSpacesStore } from "@/features/spaces";
import type { WorkspaceView } from "@/features/app-windows";
import { cn, EmptyState, inwardSide, OverlaySideProvider, PaneFrame, Surface } from "@misty/ui";
import { useSpaceMentionCounting } from "./attention";
import { DirectMessagesSidebar } from "./DirectMessagesSidebar";
import { SpaceNavigator } from "./SpaceNavigator";
import { SpaceSwitcher } from "./SpaceSwitcher";
import { ModeSidebarHeader, WorkbenchViews } from "./ModeSidebar";
import type { ChatsViewMode } from "./page_space_context";
import type { ShellMode } from "./shell_modes";
import type { RailSection } from "./use_shell_navigation";

const BrowserSidebar = lazy(() =>
  import("@/features/browser/place").then((place) => ({ default: place.BrowserSidebar })),
);

export function WorkspaceSidebar(props: {
  position?: TabSide;
  hasRail?: boolean;
  spaceSwitcher?: ReactNode;
  chatsView?: ChatsViewMode;
  chatsToggle?: ReactNode;
  footer?: ReactNode;
  mode: ShellMode;
  section?: RailSection;
  contextSpaceId?: string | null;
  onSelectContextSpace?(spaceId: string | null): void;
  onOpen(view: WorkspaceView): void;
}) {
  const position = props.position ?? "left";
  const left = position === "left";
  const spaces = useSpacesStore((s) => s.spaces);
  const chosenSpace = props.contextSpaceId
    ? spaces.find((item) => item.id === props.contextSpaceId)
    : undefined;
  const activeSpace = chosenSpace ?? spaces[0];
  useSpaceMentionCounting();
  const browser = props.section === "browser";
  const workbench = props.mode === "workbench";
  const railSide = position === "right" ? "right" : "left";
  const headerSwitcher = props.onSelectContextSpace ? (
    <SpaceSwitcher
      side={railSide}
      value={activeSpace?.id ?? null}
      onSelect={props.onSelectContextSpace}
    />
  ) : (
    props.spaceSwitcher
  );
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
                ? "border-r border-charcoal-border"
                : "border-l border-charcoal-border",
            )}
          >
            {browser ? (
              <Suspense fallback={null}>
                <BrowserSidebar />
              </Suspense>
            ) : workbench ? (
              <WorkbenchViews onOpen={props.onOpen} />
            ) : (
              <>
                <ModeSidebarHeader
                  spaceSwitcher={headerSwitcher}
                  spaceId={activeSpace?.id ?? null}
                  trailing={props.chatsToggle}
                />
                {props.chatsView === "dms" ? (
                  <DirectMessagesSidebar spaceId={activeSpace?.id ?? null} onOpen={props.onOpen} />
                ) : activeSpace ? (
                  <SpaceNavigator mode="humans" spaceId={activeSpace.id} onOpen={props.onOpen} />
                ) : (
                  <EmptyState icon={MessagesSquare} title="No Spaces yet" />
                )}
              </>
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
