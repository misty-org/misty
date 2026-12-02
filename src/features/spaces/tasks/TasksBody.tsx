import {
  EmptyState,
  ErrorState,
  ListRowSkeleton,
  PaneLoading,
  TaskCalendar,
  TaskTimeline,
  addDays,
  dayDate,
  dayString,
} from "@misty/ui";
import { TaskBoardView } from "./TaskBoardView";
import { TaskList } from "./TaskList";
import { filterCount } from "./task_view";
import { type SpaceTask } from "./task_types";
import type { TasksPageState } from "./use_tasks_page_state";
import type { TaskPageGroups } from "./use_task_page_groups";
import type { TaskPageActions } from "./use_task_page_actions";
import { sortWords } from "./task_page_keys";

export function TasksBody({
  s,
  g,
  a,
  menu,
}: {
  s: TasksPageState;
  g: TaskPageGroups;
  a: TaskPageActions;
  menu(task: SpaceTask): React.ReactNode;
}) {
  const {
    data,
    people,
    scope,
    query,
    filter,
    openId,
    focusId,
    picked,
    setMakingProject,
    month,
    setMonth,
    timelineFrom,
    setTimelineFrom,
    projects,
    project,
    layout,
    backlog,
    openTasks,
    allKnown,
    findTask,
    startTask,
    startColumn,
    archiveAll,
    updateDisplay,
    display,
  } = s;
  const { boardColumns, listGroups, ordered, scheduled } = g;
  const { quietChange, open, openById, press, move, reschedule, fieldsOf, chips } = a;
  if ((data.tasksError && !data.tasksReady) || (data.projectsError && !data.projectsReady))
    return (
      <ErrorState
        title="Tasks couldn't load"
        action={{ label: "Try again", onClick: data.retry }}
      />
    );
  if (!data.tasksReady || !data.projectsReady)
    return layout === "list" ? (
      <div className="px-2 pt-2">
        <ListRowSkeleton label="Tasks" rows={10} state />
      </div>
    ) : (
      <PaneLoading label="Loading tasks" />
    );
  if (!projects.length)
    return (
      <EmptyState
        title="No projects yet"
        line="A project holds its tasks, and may be linked to a GitHub repository."
        action={{ label: "New project", onClick: () => setMakingProject(true) }}
      />
    );
  if (layout === "board")
    return (
      <TaskBoardView
        label={project?.name ?? "Projects"}
        columns={boardColumns}
        all={allKnown}
        onOpenTask={openById}
        sortedBy={display.sort.field === "manual" ? undefined : sortWords[display.sort.field]}
        people={people}
        labels={data.labels}
        selectedId={openId ?? focusId}
        pickedIds={picked}
        hidden={display.hidden}
        hiddenFields={display.hiddenFields}
        fieldsOf={fieldsOf}
        chips={chips}
        movable
        onPress={press}
        onCreate={startColumn}
        onMove={move}
        onArchiveDone={archiveAll}
        menu={menu}
      />
    );
  if (layout === "calendar" || layout === "timeline") {
    if (!scheduled.length && !filterCount(filter) && !query)
      return (
        <EmptyState
          title="No scheduled tasks"
          line="Give tasks a start date, a due date or both to place them here."
        />
      );
    const byId = (id: string) => findTask(id);
    return layout === "calendar" ? (
      <TaskCalendar
        month={month}
        onMonthChange={setMonth}
        items={scheduled}
        weekStart={display.weekStart}
        lanes={display.showAllPerDay ? Infinity : 3}
        wrap={display.wrapTitles}
        onOpen={(id) => {
          const task = byId(id);
          if (task) open(task);
        }}
        onMove={(id, days) => {
          const task = byId(id);
          if (!task) return;
          const shift = (day?: string) =>
            day ? dayString(addDays(dayDate(day), days)) : undefined;
          quietChange(task, {
            ...(task.start_on ? { start_on: shift(task.start_on) } : {}),
            ...(task.due_on ? { due_on: shift(task.due_on) } : {}),
          });
        }}
      />
    ) : (
      <TaskTimeline
        from={timelineFrom}
        onFromChange={setTimelineFrom}
        items={scheduled}
        onOpen={(id) => {
          const task = byId(id);
          if (task) open(task);
        }}
        onChange={(id, start, end) => {
          const task = byId(id);
          if (task) reschedule(task, start, end);
        }}
      />
    );
  }
  if (!ordered.length && !openTasks.length && !filterCount(filter) && !query && !backlog)
    return (
      <EmptyState
        title={scope.kind === "mine" ? "Nothing on your plate" : "No open tasks"}
        line={
          scope.kind === "mine"
            ? "Tasks given to you show here."
            : "Make the first one, or ask an agent to file what it finds."
        }
        action={
          scope.kind === "project" ? { label: "New task", onClick: () => startTask() } : undefined
        }
      />
    );
  return (
    <TaskList
      groups={listGroups}
      all={allKnown}
      people={people}
      labels={data.labels}
      selectedId={openId}
      pickedIds={picked}
      focusedId={focusId}
      folded={display.folded}
      expanded={display.expanded}
      hidden={display.hidden}
      hiddenFields={display.hiddenFields}
      fieldsOf={fieldsOf}
      chips={chips}
      onFold={(key, isOpen) =>
        updateDisplay({
          folded: isOpen ? display.folded.filter((item) => item !== key) : [...display.folded, key],
        })
      }
      onExpand={(taskId, isOpen) =>
        updateDisplay({
          expanded: isOpen
            ? [...display.expanded, taskId]
            : display.expanded.filter((item) => item !== taskId),
        })
      }
      onPress={press}
      menu={menu}
    />
  );
}
