import { useState } from "react";
import { CalendarDays, ListTodo, Plus } from "lucide-react";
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
  notify,
} from "@misty/ui";
import { useProjectStarts } from "@/features/agents";
import { useSpaceCan } from "@/features/spaces/roles/use_space_roles";
import { ProjectStarters } from "./ProjectStarters";
import { TaskBoardView } from "./TaskBoardView";
import { TaskList } from "./TaskList";
import { filterCount } from "./task_view";
import { type SpaceTask } from "./task_types";
import type { TasksPageState } from "./use_tasks_page_state";
import type { TaskPageGroups } from "./use_task_page_groups";
import type { TaskPageActions } from "./use_task_page_actions";
import { sortWords } from "./task_page_keys";
import { addGettingStarted, gettingStarted, gettingStartedCards } from "./getting_started";

const cardIcons = [spaceIcons.agents, spaceIcons.chat, spaceIcons.artifacts, spaceIcons.projects];

function ProjectEmpty({
  kind,
  spaceId,
  projectId,
  onNewTask,
  onAddDates,
  onGettingStarted,
}: {
  kind: "tasks" | "schedule" | "backlog";
  spaceId: string;
  projectId: string;
  onNewTask(): void;
  onAddDates(): void;
  onGettingStarted(): Promise<unknown>;
}) {
  const starts = useProjectStarts(spaceId, projectId);
  const [adding, setAdding] = useState(false);
  const addStarted = () => {
    setAdding(true);
    void onGettingStarted()
      .catch(() =>
        notify({ message: "The getting-started tasks couldn't be added.", tone: "error" }),
      )
      .finally(() => setAdding(false));
  };
  return (
    <>
      {kind === "backlog" ? (
        <EmptyState
          title="Nothing planned yet"
          starters={[
            { label: "New task", icon: Plus, onClick: onNewTask },
            {
              label: "Ask an agent to plan what's next",
              icon: spaceIcons.chat,
              onClick: () =>
                starts.ask(
                  "Look through this project and add what could come later to its backlog, as tasks with the backlog status.",
                ),
            },
          ]}
        />
      ) : kind === "tasks" ? (
        <EmptyState
          title="No open tasks"
          starters={[
            { label: "New task", icon: Plus, onClick: onNewTask },
            {
              label: "Add getting-started tasks",
              icon: ListTodo,
              onClick: addStarted,
              disabled: adding,
            },
            {
              label: "Ask an agent to file tasks",
              icon: spaceIcons.chat,
              onClick: () =>
                starts.ask("Look through this project and file tasks for what needs doing next."),
            },
          ]}
        />
      ) : (
        <EmptyState
          title="No scheduled tasks"
          starters={[
            { label: "New task", icon: Plus, onClick: onNewTask },
            { label: "Add dates to a task", icon: CalendarDays, onClick: onAddDates },
            {
              label: "Ask an agent to plan the week",
              icon: spaceIcons.chat,
              onClick: () =>
                starts.ask("Plan my week: give this project's open tasks start and due dates."),
            },
          ]}
        />
      )}
      {starts.dialog}
    </>
  );
}

function StartedRow({
  projectId,
  tasks,
  onOpen,
}: {
  projectId: string;
  tasks: SpaceTask[];
  onOpen(taskId: string): void;
}) {
  const started = gettingStarted.useEntry(projectId);
  if (!started || started.hidden || started.tasks.length !== gettingStartedCards.length)
    return null;
  return (
    <div className="px-4 pt-4">
      <GetStarted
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
    me,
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
  const mayCreate = useSpaceCan(spaceId, "projects.create");
  const { boardColumns, listGroups, ordered, scheduled, backlogEmpty } = g;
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
  if (backlog && backlogEmpty === "waiting") return <PaneLoading label="Loading the backlog" />;
  if (backlog && backlogEmpty === "empty" && scope.kind === "project")
    return (
      <ProjectEmpty
        kind="backlog"
        spaceId={spaceId}
        projectId={scope.id}
        onNewTask={() => startTask("backlog")}
        onAddDates={() => startTask("backlog")}
        onGettingStarted={() => Promise.resolve()}
      />
    );
  if (
    layout === "list" &&
    !listGroups.some((group) => group.loaded === false || group.tasks.length) &&
    (query || filterCount(filter))
  )
    return <EmptyState title="No tasks match" />;
  const startGettingStarted = () =>
    scope.kind === "project"
      ? addGettingStarted(spaceId, scope.id, { labels: data.labels, assignee: me || undefined })
      : Promise.resolve();
  const started =
    scope.kind === "project" && !backlog ? (
      <StartedRow projectId={scope.id} tasks={data.tasks} onOpen={openById} />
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
    if (!scheduled.length && !filterCount(filter) && !query && scope.kind === "project")
      return (
        <ProjectEmpty
          kind="schedule"
          spaceId={spaceId}
          projectId={scope.id}
          onNewTask={() => startTask()}
          onAddDates={() => (openTasks[0] ? open(openTasks[0]) : startTask())}
          onGettingStarted={startGettingStarted}
        />
      );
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
  if (
    !ordered.length &&
    !openTasks.length &&
    !filterCount(filter) &&
    !query &&
    !backlog &&
    scope.kind === "project"
  )
    return (
      <ProjectEmpty
        kind="tasks"
        spaceId={spaceId}
        projectId={scope.id}
        onNewTask={() => startTask()}
        onAddDates={() => startTask()}
        onGettingStarted={startGettingStarted}
      />
    );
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
