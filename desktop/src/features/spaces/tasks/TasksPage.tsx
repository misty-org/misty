import { useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { PanelLeft } from "lucide-react";
import { EmptyState, FramedPage, IconButton } from "@misty/ui";
import type { Space } from "@/features/spaces/api/dto/core";
import { useUnfocusedKeys } from "@/shared/hooks/use_unfocused_keys";
import { useWorkspaceViewTitleSafe } from "@/shared/lib/workspace_title_port";
import type { SpaceTeam } from "@misty/work/tasks/task_types";
import { projectRepositoryPort } from "@/features/spaces/code-review/project_ports";
import type { StartRepositoryWorkspace } from "@/features/spaces/code-review/ProjectRepositoryViews";
import { taskViews, type WorkspaceFor } from "./TaskViewSetup";
import { TasksDialogs } from "./TasksDialogs";
import { trailOf } from "./TasksHeader";
import { TasksPlace } from "./TasksPlace";
import { TasksSidebar, TasksSidebarBar, TasksSidebarSectionBar } from "./TasksSidebar";
import { taskPageKeys } from "./task_page_keys";
import { tasksSidebar } from "./tasks_sidebar";
import { useTaskPageActions } from "./use_task_page_actions";
import { useTaskPageGroups } from "./use_task_page_groups";
import { useTasksDestination } from "./use_tasks_destination";
import { useTasksPageState } from "./use_tasks_page_state";
import { useWorkspaceViewFocused } from "@/features/app-windows";
import { useTasksSidebarHost } from "./tasks_sidebar_host";
import { useTasksTravel } from "./use_tasks_travel";

export interface TasksPageProps {
  /** The Space whose tasks these are. */
  space: Space;
  initialSearch?: string;
  /** Opens a checkout's changes and commits in Build. */
  onOpenInBuild?(checkout: string): void;
  /** Optional top mode header (Build | Tasks | Automations) matching Build and Social. */
  sidebarModeHeader?: ReactNode;
  /**
   * When true, Tasks claims the shell's single sidebar via portal instead of rendering a second
   * inline sidebar inside the tab.
   */
  externalSidebar?: boolean;
  /** Optional explicit host element override; defaults to the active shell sidebar slot. */
  sidebarHost?: HTMLElement | null;
  /** Optional navigation rendered at the top of the portaled sidebar (e.g. Back to Build). */
  sidebarTop?: ReactNode;
  startRepositoryWorkspace?: StartRepositoryWorkspace;
  workspaceFor?: WorkspaceFor;
}

const missing = (error: unknown) => (error as { status?: number } | null)?.status === 404;

/** A Space's tasks: its places and its teams beside the one that is open. */
export function TasksPage({
  space,
  initialSearch,
  onOpenInBuild,
  sidebarModeHeader,
  externalSidebar,
  sidebarHost,
  sidebarTop,
  startRepositoryWorkspace,
  workspaceFor,
}: TasksPageProps) {
  const focused = useWorkspaceViewFocused();
  const shellHost = useTasksSidebarHost((state) => state.host);
  const shellTop = useTasksSidebarHost((state) => state.top);
  const claimShellSidebar = Boolean(externalSidebar || sidebarHost);
  const portalTarget = claimShellSidebar && focused ? (sidebarHost ?? shellHost) : null;
  const portalTop = sidebarTop ?? shellTop;
  const s = useTasksPageState({ space, initialSearch });
  const g = useTaskPageGroups(s);
  const a = useTaskPageActions(s, g);
  const { keys, onUnfocusedKey } = taskPageKeys(s, g, a);
  useUnfocusedKeys(s.root, onUnfocusedKey);
  useTasksDestination(s);
  useTasksTravel(s);
  useWorkspaceViewTitleSafe(undefined, s.pageTask?.title ?? trailOf(s).at(-1)?.label ?? "Tasks");
  const folded = tasksSidebar.useFolded();
  const [linking, setLinking] = useState<SpaceTeam | null>(null);
  const views = taskViews(s, a, workspaceFor);
  const hasRepositories = Boolean(projectRepositoryPort.maybe());

  // The sidebar is away, so the bar on top brings it back (only when using the inline sidebar).
  const lead =
    !claimShellSidebar && folded ? (
      <IconButton label="Show sidebar" shortcut="[" onClick={tasksSidebar.toggle}>
        <PanelLeft />
      </IconButton>
    ) : null;

  // What is hovered is what the keys act on, until J or K picks another.
  const onMouseMove = (event: React.MouseEvent) => {
    if (!event.movementX && !event.movementY) return;
    const row = (event.target as HTMLElement).closest?.<HTMLElement>(
      "[data-task-id], [data-reorder-item]",
    );
    s.hovered.current = row?.dataset.taskId ?? row?.dataset.reorderItem ?? null;
  };
  const page = (
    <div
      className="contents"
      onMouseMove={onMouseMove}
      onMouseLeave={() => {
        s.hovered.current = null;
      }}
    >
      {!s.data.teamsReady && missing(s.data.teamsError) ? (
        <FramedPage autoSaveId="tasks">
          <EmptyState
            title="Tasks needs a newer Misty server"
            explain
            line="This page has teams, projects and an inbox that the server doesn't know yet. Update the server, then try again."
            action={{ label: "Try again", onClick: s.data.retry }}
          />
        </FramedPage>
      ) : (
        <TasksPlace
          s={s}
          g={g}
          a={a}
          views={views}
          lead={lead}
          onOpenInBuild={onOpenInBuild}
          startRepositoryWorkspace={startRepositoryWorkspace}
          onLink={setLinking}
        />
      )}
    </div>
  );
  const sidebarContent = (
    <TasksSidebar
      s={s}
      a={a}
      reviews={hasRepositories && s.teams.some((team) => team.repository_url)}
    />
  );

  return (
    <div ref={s.root} className="contents" {...keys}>
      {claimShellSidebar ? (
        <>
          {portalTarget
            ? createPortal(
                <div className="flex min-h-0 flex-1 flex-col gap-0.5 pt-(--ui-bar-inset)">
                  <TasksSidebarSectionBar s={s} />
                  {portalTop}
                  <TasksSidebar
                    s={s}
                    a={a}
                    flush
                    reviews={hasRepositories && s.teams.some((team) => team.repository_url)}
                  />
                </div>,
                portalTarget,
              )
            : null}
          <div className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">{page}</div>
        </>
      ) : (
        <FramedPage
          autoSaveId="tasks-places"
          start={{
            id: "places",
            label: "Resize the sidebar",
            width: 240,
            minWidth: 204,
            maxWidth: 340,
            keep: true,
            collapsed: folded,
            headerLine: false,
            header: sidebarModeHeader ? (
              <div className="flex w-full flex-col">
                {sidebarModeHeader}
                <TasksSidebarBar s={s} />
              </div>
            ) : (
              <TasksSidebarBar s={s} />
            ),
            content: sidebarContent,
          }}
        >
          {page}
        </FramedPage>
      )}
      <TasksDialogs
        s={s}
        a={a}
        canRun={views.canRun}
        workspaceOf={views.workspaceOf}
        linking={linking ?? undefined}
        onLinked={() => {
          if (linking) s.go({ kind: "repository", id: linking.id });
          setLinking(null);
        }}
        onLinkClosed={() => setLinking(null)}
      />
    </div>
  );
}
