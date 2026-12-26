import { type ReactNode, useState } from "react";
import { Navigation, PanelLeft } from "lucide-react";
import { EmptyState, FramedPage, IconButton, useTouch } from "@misty/ui";
import type { Space } from "@/features/spaces/api/dto/core";
import { useUnfocusedKeys } from "@/shared/hooks/use_unfocused_keys";
import type { SpaceTeam } from "@misty/work/tasks/task_types";
import { projectRepositoryPort } from "./project_ports";
import type { StartRepositoryWorkspace } from "./ProjectRepositoryViews";
import { taskViews, type WorkspaceFor } from "./TaskViewSetup";
import { TasksDialogs } from "./TasksDialogs";
import { TasksPlace } from "./TasksPlace";
import { TasksSidebar, TasksSidebarBar } from "./TasksSidebar";
import { taskPageKeys } from "./task_page_keys";
import { tasksSidebar } from "./tasks_sidebar";
import { useTaskPageActions } from "./use_task_page_actions";
import { useTaskPageGroups } from "./use_task_page_groups";
import { useTasksDestination } from "./use_tasks_destination";
import { useTasksPageState } from "./use_tasks_page_state";

export interface TasksPageProps {
  /** The Space whose tasks these are. */
  space: Space;
  spacePicker?: ReactNode;
  initialSearch?: string;
  onExternalIssues?(): void;
  startRepositoryWorkspace?: StartRepositoryWorkspace;
  workspaceFor?: WorkspaceFor;
}

const missing = (error: unknown) => (error as { status?: number } | null)?.status === 404;

/** A Space's tasks: its places and its teams beside the one that is open. */
export function TasksPage({
  space,
  spacePicker,
  initialSearch,
  onExternalIssues,
  startRepositoryWorkspace,
  workspaceFor,
}: TasksPageProps) {
  const s = useTasksPageState({ space, initialSearch });
  const g = useTaskPageGroups(s);
  const a = useTaskPageActions(s, g);
  const { keys, onUnfocusedKey } = taskPageKeys(s, g, a);
  useUnfocusedKeys(s.root, onUnfocusedKey);
  useTasksDestination(s);
  const touch = useTouch();
  const folded = tasksSidebar.useFolded();
  const [linking, setLinking] = useState<SpaceTeam | null>(null);
  const [calendarSlot, setCalendarSlot] = useState<HTMLDivElement | null>(null);
  const views = taskViews(s, a, workspaceFor);
  const hasRepositories = Boolean(projectRepositoryPort.maybe());

  // The sidebar is away, so the bar on top says which Space this is and brings it back.
  const lead = touch ? (
    <>
      <IconButton label="Go to" onClick={() => s.setJumping("place")}>
        <Navigation />
      </IconButton>
      {spacePicker}
    </>
  ) : folded ? (
    <>
      <IconButton label="Show sidebar" shortcut="[" onClick={tasksSidebar.toggle}>
        <PanelLeft />
      </IconButton>
      {spacePicker ? <div className="flex min-w-0">{spacePicker}</div> : null}
    </>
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
      onMouseMove={touch ? undefined : onMouseMove}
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
          touch={touch}
          calendarSlot={calendarSlot}
          onExternalIssues={onExternalIssues}
          startRepositoryWorkspace={startRepositoryWorkspace}
          onLink={setLinking}
        />
      )}
    </div>
  );
  return (
    <div ref={s.root} className="contents" {...keys}>
      {touch ? (
        page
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
            header: <TasksSidebarBar s={s} spacePicker={spacePicker} />,
            content: (
              <TasksSidebar
                s={s}
                a={a}
                reviews={hasRepositories && s.teams.some((team) => team.repository_url)}
                calendarSlot={setCalendarSlot}
              />
            ),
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
