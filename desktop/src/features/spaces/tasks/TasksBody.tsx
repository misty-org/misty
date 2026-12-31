import { EmptyState, ErrorState, PaneLoading, TaskTimeline } from "@misty-ui/desktop";
import { TaskBoardView } from "./TaskBoardView";
import { TaskList } from "./TaskList";
import type { TaskViewProps } from "./TaskRows";
import type { TasksPageState } from "./useTasksPageState";
import { noFilter } from "@misty/work/tasks/taskView";

const nothingIn: Record<string, string> = {
  mine: "Nothing on your plate",
  subscribed: "You aren't subscribed to any tasks",
  recent: "Tasks you open show up here",
  triage: "Nothing to look at",
  cycle: "No tasks in this cycle",
  created: "You haven't made any tasks",
  active: "No active tasks",
  backlog: "The backlog is empty",
  all: "No tasks yet",
};

function NoTasks({ s, title }: { s: TasksPageState; title: string }) {
  return (
    <EmptyState
      title={title}
      action={s.mayAdd ? { label: "New task", onClick: () => s.startTask() } : undefined}
    />
  );
}

/** The open view's tasks, in its layout. */
export function TasksBody(props: TaskViewProps) {
  const { s, g, a } = props;
  const { data, layout } = s;
  if ((data.tasksError && !data.tasksReady) || (data.teamsError && !data.teamsReady))
    return (
      <ErrorState
        title="Tasks couldn't load"
        action={{ label: "Try again", onClick: data.retry }}
      />
    );
  if (!data.tasksReady || !data.teamsReady) return <PaneLoading label="Loading tasks" />;
  if (!s.teams.length) return <NoTasks s={s} title="No tasks yet" />;
  if (g.narrowed && !g.groups.some((group) => group.tasks.length)) {
    const hidden = s.viewTasks.length;
    return (
      <EmptyState
        title="No tasks match the filters"
        explain
        line={
          hidden ? `${hidden === 1 ? "1 task" : `${hidden} tasks`} hidden by filters` : undefined
        }
        action={{
          label: "Clear filters",
          variant: "secondary",
          onClick: () => {
            s.setFilter(noFilter);
            s.setSearching(false);
          },
        }}
      />
    );
  }
  if (layout === "board") return <TaskBoardView {...props} />;
  if (layout === "timeline")
    return g.scheduled.length ? (
      <TaskTimeline
        from={s.timelineFrom}
        onFromChange={s.setTimelineFrom}
        items={g.scheduled}
        onOpen={(id) => a.openById(id)}
        onChange={(id, start, end) => {
          const task = s.findTask(id);
          if (task) a.reschedule(task, start, end);
        }}
      />
    ) : (
      <EmptyState title="No tasks with dates" />
    );
  // A list that isn't grouped is one group, which is there even while it is empty.
  if (g.groups.every((group) => group.key === "none" && !group.tasks.length))
    return <NoTasks s={s} title={nothingIn[s.view.id] ?? "No tasks here"} />;
  return <TaskList {...props} />;
}
