import {
  EmptyState,
  ErrorState,
  GetStarted,
  PaneLoading,
  spaceIcons,
  TaskCalendar,
  TaskTimeline,
  addDays,
  dayDate,
  dayString,
} from "@misty/ui";
import { useSpaceCan } from "@/features/spaces/roles/use_space_roles";
import { ProjectStarters } from "./ProjectStarters";
import { TaskBoardView } from "./TaskBoardView";
import { TaskList } from "./TaskList";
import { filterCount } from "@misty/work/tasks/task_view";
import { type SpaceTask } from "@misty/work/tasks/task_types";
import type { TasksPageState } from "./use_tasks_page_state";
import type { TaskPageGroups } from "./use_task_page_groups";
import type { TaskPageActions } from "./use_task_page_actions";
import { sortWords } from "./task_page_keys";
import { gettingStartedCards } from "@misty/work/tasks/getting_started";
import { gettingStarted } from "./getting_started";

const cardIcons = [spaceIcons.agents, spaceIcons.chat, spaceIcons.artifacts, spaceIcons.projects];

function StartedRow({
  projectId,
  tasks,
  compact,
  onOpen,
}: {
  projectId: string;
  tasks: SpaceTask[];
  compact?: boolean;
  onOpen(taskId: string): void;
}) {
  const started = gettingStarted.useEntry(projectId);
  if (!started || started.hidden || started.tasks.length !== gettingStartedCards.length)
    return null;
  return (
    <div className="px-4 pt-4">
      <GetStarted
        compact={compact}
        steps={gettingStartedCards.map((card, index) => {
          const id = started.tasks[index];
          return {
            id,
            label: card.label,
            icon: cardIcons[index],
            status: tasks.find((task) => task.id === id)?.status ?? "done",
            onSelect: () => onOpen(id),
          };
        })}
        onHide={() =>
          gettingStarted.set(projectId, (current) => current && { ...current, hidden: true })
        }
      />
    </div>
  );
}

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
    spaceId,
    data,
    people,
    scope,
    query,
    filter,
    openId,
    focusId,
    picked,
    setMakingProject,
    setGuided,
    month,
    setMonth,
    timelineFrom,
    setTimelineFrom,
    projects,
    project,
    layout,
    openTasks,
    allKnown,
    findTask,
    startTask,
    startColumn,
    archiveAll,
    updateDisplay,
    display,
  } = s;
  const mayCreate = useSpaceCan(spaceId, "projects.create");
  const { boardColumns, listGroups, ordered, scheduled } = g;
  const { quietChange, open, openById, press, move, reschedule, fieldsOf, chips } = a;
  if ((data.tasksError && !data.tasksReady) || (data.projectsError && !data.projectsReady))
    return (
      <ErrorState
        title="Tasks couldn't load"
        action={{ label: "Try again", onClick: data.retry }}
      />
    );
  if (!data.tasksReady || !data.projectsReady) return <PaneLoading label="Loading tasks" />;
  if (!projects.length)
    return (
      <ProjectStarters
        spaceId={spaceId}
        title={mayCreate ? "Start your first project" : "No projects yet"}
        onNewProject={
          mayCreate
            ? (withSteps) => {
                setGuided(withSteps);
                setMakingProject(true);
              }
            : undefined
        }
      />
    );
  if (
    layout === "list" &&
    !listGroups.some((group) => group.loaded === false || group.tasks.length) &&
    (query || filterCount(filter))
  )
    return <EmptyState title="No tasks match" />;
  const started =
    scope.kind === "project" ? (
      <StartedRow
        projectId={scope.id}
        tasks={data.tasks}
        compact={Boolean(openId)}
        onOpen={openById}
      />
    ) : null;
  if (layout === "board")
    return (
      <>
        {started}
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
      </>
    );
  if (layout === "calendar" || layout === "timeline") {
    if (!scheduled.length && !filterCount(filter) && !query)
      return <EmptyState title="No scheduled tasks" />;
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
        onAddDay={(day) => startTask(undefined, undefined, undefined, day)}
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
  if (!ordered.length && !openTasks.length && !filterCount(filter) && !query)
    return <EmptyState title={scope.kind === "mine" ? "Nothing on your plate" : "No open tasks"} />;
  return (
    <>
      {started}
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
            folded: isOpen
              ? display.folded.filter((item) => item !== key)
              : [...display.folded, key],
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
    </>
  );
}
