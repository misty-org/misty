import { useState } from "react";
import { EmptyState, FramedPage, Portal } from "@misty-ui/desktop";
import type { Space } from "@features/spaces/api/dto/core";
import { useUnfocusedKeys } from "@shared/hooks/useUnfocusedKeys";
import { useWorkspaceViewTitle } from "@app/windows";
import type { SpaceTeam } from "@misty/core/tasks/taskTypes";
import type { StartRepositoryWorkspace } from "@features/spaces/code-review/ProjectRepositoryViews";
import { taskViews, type WorkspaceFor } from "./TaskViewSetup";
import { TasksDialogs } from "./TasksDialogs";
import { trailOf } from "./TasksHeader";
import { TasksPlace } from "./TasksPlace";
import { TasksSidebar, TasksSidebarSectionBar } from "./TasksSidebar";
import { taskPageKeys } from "./taskPageKeys";
import { useTaskPageActions } from "./useTaskPageActions";
import { useTaskPageGroups } from "./useTaskPageGroups";
import { useTasksDestination } from "./useTasksDestination";
import { useTasksPageState } from "./useTasksPageState";
import { useWorkspaceViewFocused } from "@app/windows";
import { useTasksSidebarHost } from "./tasksSidebarHost";
import { useTasksTravel } from "./useTasksTravel";

export interface TasksPageProps {
  /** The Space whose tasks these are. */
  space: Space;
  /** Opens a checkout's changes and commits in Build. */
  onOpenInBuild?(checkout: string): void;
  startRepositoryWorkspace?: StartRepositoryWorkspace;
  workspaceFor?: WorkspaceFor;
}

const missing = (error: unknown) => (error as { status?: number } | null)?.status === 404;

/** A Space's tasks: the place that is open, with its places and its teams in the window's sidebar. */
export function TasksPage({
  space,
  onOpenInBuild,
  startRepositoryWorkspace,
  workspaceFor,
}: TasksPageProps) {
  const focused = useWorkspaceViewFocused();
  const host = useTasksSidebarHost((state) => state.host);
  const s = useTasksPageState({ space });
  const g = useTaskPageGroups(s);
  const a = useTaskPageActions(s, g);
  const { keys, onUnfocusedKey } = taskPageKeys(s, g, a);
  useUnfocusedKeys(s.root, onUnfocusedKey);
  useTasksDestination(s);
  useTasksTravel(s);
  useWorkspaceViewTitle(undefined, s.pageTask?.title ?? trailOf(s).at(-1)?.label ?? "Tasks");
  const [linking, setLinking] = useState<SpaceTeam | null>(null);
  const views = taskViews(s, a, workspaceFor);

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
          onOpenInBuild={onOpenInBuild}
          startRepositoryWorkspace={startRepositoryWorkspace}
          onLink={setLinking}
        />
      )}
    </div>
  );
  return (
    <div ref={s.root} className="contents" {...keys}>
      {host && focused ? (
        <Portal container={host}>
          <div className="flex min-h-0 flex-1 flex-col gap-0.5 pt-(--ui-bar-inset)">
            <TasksSidebarSectionBar s={s} />
            <TasksSidebar s={s} a={a} reviews={s.teams.some((team) => team.repository_url)} />
          </div>
        </Portal>
      ) : null}
      <div className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">{page}</div>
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
