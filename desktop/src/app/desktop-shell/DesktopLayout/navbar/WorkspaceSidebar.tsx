import { memo, useLayoutEffect, useRef, type ReactNode } from "react";
import { MessagesSquare } from "lucide-react";
import type { TabSide } from "@app/shell/dockingLayout";
import { useWindowSpace } from "@features/spaces";
import {
  setLibrarySidebarHost,
  setTasksSidebarHost,
  useLibrarySidebarHost,
  useTasksSidebarHost,
} from "@features/spaces/spaceScreens";
import type { WorkspaceView } from "@app/windows";
import {
  cn,
  EmptyState,
  inwardSide,
  OverlaySideProvider,
  PaneFrame,
  Surface,
} from "@misty-ui/desktop";
import { DirectMessagesSidebar } from "./DirectMessagesSidebar";
import { SpaceNavigator } from "./SpaceNavigator";
import { lazyPart } from "@shared/lib/LazyPart";
import {
  BuildModeHeader,
  BuildSidebarNav,
} from "@features/build/BuildModeHeader";
import { ModeSidebarHeader, WorkbenchViews } from "./ModeSidebar";
import type { ChatsViewMode } from "./pageSpaceContext";
import { useNavigationOwner, type ShellMode } from "@app/shell/shellModes";
import type { RailSection } from "@app/shell/pageDestinations";

const BrowserSidebar = lazyPart(() =>
  import("@features/agents/agent-browser/BrowserWithAgents").then(
    (module) => module.BrowserSidebarWithAgents,
  ),
);
const WorkflowsSidebar = lazyPart(() =>
  import("@features/automations/WorkflowsSidebar").then(
    (module) => module.WorkflowsSidebar,
  ),
);

function TasksSidebarHostSlot() {
  const ref = useRef<HTMLDivElement | null>(null);
  useLayoutEffect(() => {
    const node = ref.current;
    setTasksSidebarHost(node, null);
    return () => {
      if (useTasksSidebarHost.getState().host === node) {
        setTasksSidebarHost(null, null);
      }
    };
  }, []);
  return <div ref={ref} data-slot="tasks-sidebar-host" className="flex min-h-0 flex-1 flex-col" />;
}

function LibrarySidebarHostSlot() {
  const ref = useRef<HTMLDivElement | null>(null);
  useLayoutEffect(() => {
    const node = ref.current;
    setLibrarySidebarHost(node);
    return () => {
      if (useLibrarySidebarHost.getState().host === node) {
        setLibrarySidebarHost(null);
      }
    };
  }, []);
  return (
    <div ref={ref} data-slot="library-sidebar-host" className="flex min-h-0 flex-1 flex-col" />
  );
}

export const WorkspaceSidebar = memo(function WorkspaceSidebar(props: {
  position?: TabSide;
  hasRail?: boolean;
  chatsView?: ChatsViewMode;
  chatsToggle?: ReactNode;
  footer?: ReactNode;
  mode: ShellMode;
  section?: RailSection;
  onOpen(view: WorkspaceView): void;
}) {
  const position = props.position ?? "left";
  const left = position === "left";
  const space = useWindowSpace();
  const { account } = useNavigationOwner();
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
              left ? "border-r" : "border-l",
            )}
          >
            {props.section === "browser" ? (
              <BrowserSidebar />
            ) : props.section === "library" ? (
              <>
                <ModeSidebarHeader spaceId={space?.id ?? null} />
                <LibrarySidebarHostSlot />
              </>
            ) : props.section === "automations" || props.section === "tasks" || workbench ? (
              <>
                <BuildModeHeader />
                <BuildSidebarNav activePage={props.section ?? "work"} onOpen={props.onOpen} />
                {props.section === "automations" ? (
                  <WorkflowsSidebar key={account} onOpen={props.onOpen} />
                ) : props.section === "tasks" ? (
                  <TasksSidebarHostSlot />
                ) : (
                  <WorkbenchViews onOpen={props.onOpen} />
                )}
              </>
            ) : (
              <>
                <ModeSidebarHeader spaceId={space?.id ?? null} trailing={props.chatsToggle} />
                {props.chatsView === "dms" ? (
                  <DirectMessagesSidebar spaceId={space?.id ?? null} onOpen={props.onOpen} />
                ) : space ? (
                  <SpaceNavigator mode="humans" spaceId={space.id} onOpen={props.onOpen} />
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
});
