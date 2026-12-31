import { Bot, CalendarClock, ListTodo } from "lucide-react";
import {
  FramedBar,
  NavList,
  NavRow,
  NavRowCount,
  NavRowLabel,
  OverflowFadeText,
  Separator,
  Text,
} from "@misty-ui/desktop";
import {
  allLayoutViews,
  pageOfRoute,
  useWorkspaceStore,
  type MistyPage,
  type WorkspaceView,
} from "@/features/app-windows";
import { useWindowSpace } from "@/features/spaces";
import { globalPagePath } from "@/desktop/shell/DesktopLayout/navbar/shellModes";
import { revealPage } from "@/desktop/shell/DesktopLayout/navbar/useShellNavigation";
import { useWorkflowsWaiting } from "@/desktop/shell/DesktopLayout/workflows/workflowsWaiting";

/**
 * Top sidebar header for Build — always displays the active Space's name (falling back to "Build"
 * when no Space is active), with a full-width hairline below.
 */
export function BuildModeHeader() {
  const space = useWindowSpace();
  const title = space?.name || "Build";

  return (
    <>
      <FramedBar
        aria-label="Current Space"
        size="main"
        className="px-2"
        data-misty-window-drag-block="true"
        start={
          <Text as="h1" weight="semibold" size="control" className="min-w-0 pl-(--ui-icon-inset)">
            <OverflowFadeText>{title}</OverflowFadeText>
          </Text>
        }
      />
      <Separator />
    </>
  );
}

/**
 * Persistent top navigation rows shared across Build, Tasks, and Automations.
 * Only the lower portion of the sidebar below the divider switches when moving between tabs.
 */
export function BuildSidebarNav({
  activePage,
  onOpen,
}: {
  activePage: MistyPage;
  onOpen(view: WorkspaceView): void;
}) {
  const workflowsWaiting = useWorkflowsWaiting().length;

  const openBuild = () => {
    const last = allLayoutViews(useWorkspaceStore.getState().layout)
      .filter(
        (item) =>
          !item.placeholder &&
          (pageOfRoute(item.route) === "work" || pageOfRoute(item.route) === "bots"),
      )
      .sort((a, b) => b.lastFocusedAt - a.lastFocusedAt)[0];
    if (last) onOpen(last);
    else revealPage(globalPagePath("workbench"), onOpen);
  };

  return (
    <>
      <div className="shrink-0 px-2 py-(--ui-bar-inset)">
        <NavList>
          <NavRow
            compact
            current={activePage === "work" || activePage === "bots"}
            onClick={openBuild}
          >
            <Bot aria-hidden="true" />
            <NavRowLabel className="flex-1">Agents</NavRowLabel>
          </NavRow>
          <NavRow
            compact
            current={activePage === "tasks"}
            onClick={() => revealPage(globalPagePath("agent-tasks"), onOpen)}
          >
            <ListTodo aria-hidden="true" />
            <NavRowLabel className="flex-1">Tasks</NavRowLabel>
          </NavRow>
          <NavRow
            compact
            current={activePage === "automations"}
            onClick={() => revealPage(globalPagePath("automations"), onOpen)}
          >
            <CalendarClock aria-hidden="true" />
            <NavRowLabel className="flex-1">Automations</NavRowLabel>
            {workflowsWaiting > 0 ? <NavRowCount count={workflowsWaiting} /> : null}
          </NavRow>
        </NavList>
      </div>
      <Separator />
    </>
  );
}
