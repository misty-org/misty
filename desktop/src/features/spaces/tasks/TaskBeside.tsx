import { useEffect, useRef } from "react";
import { PaneLoading } from "@misty-ui/desktop";
import type { Space } from "@/features/spaces/api/dto/core";
import { requestOpenRoute } from "@/shared/lib/openRoute";
import { TaskPanel } from "./TaskPanel";
import { taskViews } from "./TaskViewSetup";
import { TasksDialogs } from "./TasksDialogs";
import { useTaskPageActions } from "./useTaskPageActions";
import { useTaskPageGroups } from "./useTaskPageGroups";
import { useTasksPageState } from "./useTasksPageState";

const nothing = () => undefined;

/** One task of any Space, beside a page that isn't Tasks. */
export function TaskBeside({
  space,
  taskId,
  onClose,
}: {
  space: Space;
  taskId: string;
  onClose(): void;
}) {
  const s = useTasksPageState({ space, initialSearch: "" });
  const g = useTaskPageGroups(s);
  const a = useTaskPageActions(s, g);
  const views = taskViews(s, a);
  const { openById } = a;
  const show = useRef(openById);
  useEffect(() => {
    show.current = openById;
  });
  useEffect(() => show.current(taskId, space.id), [taskId, space.id]);
  // It says it is closed when the task is deleted or put away.
  const opened = useRef(false);
  const shown = s.openTask ?? s.pageTask;
  useEffect(() => {
    if (shown) opened.current = true;
    else if (opened.current) onClose();
  }, [shown, onClose]);
  return (
    <>
      {shown ? (
        <TaskPanel
          key={shown.id}
          {...views.viewProps(shown)}
          onClose={onClose}
          onOpenPage={(task) =>
            requestOpenRoute(
              `/tasks?${new URLSearchParams({ space: task.space_id, task: task.id, page: "1" })}`,
            )
          }
        />
      ) : (
        <PaneLoading label="Loading task" />
      )}
      <TasksDialogs
        s={s}
        a={a}
        canRun={views.canRun}
        workspaceOf={views.workspaceOf}
        onLinked={nothing}
        onLinkClosed={nothing}
      />
    </>
  );
}
