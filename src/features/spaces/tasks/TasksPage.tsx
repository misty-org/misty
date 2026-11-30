import { ArrowUpDown, CalendarClock, Clock, Kanban, List, Plus, SignalHigh } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import {
  Button,
  CollectionFilterMenu,
  CollectionSortMenu,
  EmptyState,
  ErrorState,
  FramedBar,
  FramedPage,
  IconButton,
  ListRowSkeleton,
  SearchField,
  ToolbarDivider,
  notify,
  taskPriorities,
  taskPriorityName,
  useCollectionView,
  useConfirmDelete,
} from "@misty/ui";
import { useAuth } from "@/features/account";
import { useShortcutHandler } from "@/features/shortcuts";
import type { Space } from "../api/dto/core";
import { startAgentOnTask } from "./agent_work";
import { catchUpWithGitHub } from "./github_sync";
import { NewProjectDialog } from "./NewProjectDialog";
import { NewTaskDialog, type NewTaskStart } from "./NewTaskDialog";
import { TaskBoardView } from "./TaskBoardView";
import { useTaskPeople } from "./TaskFace";
import { TaskList } from "./TaskList";
import { TaskPanel } from "./TaskPanel";
import { TasksRail, scopeKey, type TaskScope } from "./TasksRail";
import { TaskMenuItems } from "./TaskMenus";
import { taskKeyAction } from "./task_keys";
import {
  filterActive,
  filterTasks,
  noFilter,
  sortTasks,
  type TaskFilter,
  type TaskSort,
} from "./task_view";
import { tasksApi } from "./tasks_api";
import { useTasksData } from "./use_tasks";
import type { SpaceTask, TaskChange, TaskStatus } from "./task_types";

const listOrder: TaskStatus[] = ["in_progress", "in_review", "todo", "backlog"];

const sortOptions = [
  { value: "manual", label: "Manual", icon: ArrowUpDown },
  { value: "priority", label: "Priority", icon: SignalHigh },
  { value: "due", label: "Due date", icon: CalendarClock },
  { value: "updated", label: "Last updated", icon: Clock },
] as const;

export function TasksPage({ spaceId }: { spaceId: string; space: Space }) {
  const { user } = useAuth();
  const me = user?.id ?? "";
  const data = useTasksData(spaceId);
  const people = useTaskPeople(spaceId);
  const { confirm, dialog } = useConfirmDelete();
  const [scope, setScope] = useState<TaskScope>({ kind: "all" });
  const [layout, setLayout] = useCollectionView(`tasks:${spaceId}`, "list");
  const board = layout === "grid";
  const [sort, setSort] = useState<TaskSort>("manual");
  const [filter, setFilter] = useState<TaskFilter>(noFilter);
  const [openId, setOpenId] = useState<string | null>(null);
  const [pickedId, setPickedId] = useState<string | null>(null);
  const [creating, setCreating] = useState<NewTaskStart | null>(null);
  const [makingProject, setMakingProject] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const toldAboutGh = useRef(false);

  const projects = useMemo(
    () => data.projects.filter((item) => !item.archived_at),
    [data.projects],
  );
  const project =
    scope.kind === "project" ? projects.find((item) => item.id === scope.id) : undefined;
  const closedKey = scope.kind === "project" ? scope.id : "";
  const closedPage = data.closed[closedKey];

  const inScope = (task: SpaceTask) =>
    scope.kind === "project"
      ? task.project_id === scope.id
      : scope.kind === "mine"
        ? task.assignee_user_id === me
        : true;
  const visible = sortTasks(filterTasks(data.tasks.filter(inScope), filter, me), sort);
  const closed = closedPage ? filterTasks(closedPage.tasks.filter(inScope), filter, me) : undefined;
  const ordered = listOrder.flatMap((status) => visible.filter((task) => task.status === status));
  const openTask =
    data.tasks.find((task) => task.id === openId) ??
    closedPage?.tasks.find((task) => task.id === openId) ??
    null;

  const targets = useMemo(() => (project ? [project] : projects), [project, projects]);
  useEffect(() => {
    if (!targets.length) return;
    void Promise.all(
      targets.map((item) => catchUpWithGitHub(spaceId, item).catch(() => "ok" as const)),
    ).then((results) => {
      if (results.includes("no_gh") && !toldAboutGh.current) {
        toldAboutGh.current = true;
        notify({ message: "Sign in to GitHub with gh to see pull requests on tasks." });
      }
    });
  }, [spaceId, targets]);

  const loadClosed = data.loadClosed;
  useEffect(() => {
    if (board && !closedPage) void loadClosed(closedKey).catch(() => undefined);
  }, [board, closedKey, closedPage, loadClosed]);

  const defaultProject = project?.id ?? projects[0]?.id ?? "";
  const startTask = (status: TaskStatus = "todo", parent?: SpaceTask) => {
    if (!defaultProject && !parent) {
      setMakingProject(true);
      return;
    }
    setCreating({ projectId: parent?.project_id ?? defaultProject, status, parent });
  };
  useShortcutHandler("tasks.new", () => startTask(), Boolean(defaultProject));

  const giveToAgent = (task: SpaceTask) =>
    void startAgentOnTask(
      task,
      data.projects.find((item) => item.id === task.project_id),
    )
      .then((threadId) => (threadId ? data.update(task, { agent_thread_id: threadId }) : undefined))
      .catch((error: unknown) =>
        notify({
          message:
            error instanceof Error ? error.message : "The agent couldn't start on this task.",
          tone: "error",
        }),
      );
  const change = (task: SpaceTask, next: TaskChange) =>
    data.update(task, next).then(
      (saved) => {
        if (next.assignee_agent_id && next.assignee_agent_id !== task.assignee_agent_id)
          giveToAgent(saved);
        return saved;
      },
      (error: unknown) => {
        notify({
          message: error instanceof Error ? error.message : "That change didn't save.",
          tone: "error",
        });
        throw error;
      },
    );
  const copy = (text: string, what: string) => {
    void navigator.clipboard.writeText(text).then(
      () => notify({ message: `${what} copied` }),
      () => notify({ message: `${what} couldn't be copied`, tone: "error" }),
    );
  };
  const remove = (task: SpaceTask) =>
    void confirm({
      title: `Delete ${task.key}?`,
      what: `"${task.title}" and its comments go for good.`,
      onConfirm: async () => {
        await tasksApi.deleteTask(spaceId, task.id);
        if (openId === task.id) setOpenId(null);
      },
    });
  const menu = (task: SpaceTask) => (
    <TaskMenuItems
      task={task}
      people={people}
      labels={data.labels}
      onChange={(next) => void change(task, next).catch(() => undefined)}
      onCopy={copy}
      onArchive={() => void change(task, { archived: true }).catch(() => undefined)}
      onDelete={() => remove(task)}
    />
  );
  const open = (task: SpaceTask) => {
    setOpenId(task.id);
    setPickedId(task.id);
  };
  const step = (direction: -1 | 1) => {
    const at = ordered.findIndex((task) => task.id === (openId ?? pickedId));
    const next = ordered[Math.min(ordered.length - 1, Math.max(0, at + direction))];
    if (next) open(next);
  };
  const move = (taskId: string, status: TaskStatus, beforeId: string | null) => {
    const task =
      data.tasks.find((item) => item.id === taskId) ??
      closedPage?.tasks.find((item) => item.id === taskId);
    if (!task) return;
    const column = sortTasks(
      data.tasks.filter(
        (item) =>
          item.project_id === task.project_id && item.status === status && item.id !== taskId,
      ),
      "manual",
    );
    const found = beforeId ? column.findIndex((item) => item.id === beforeId) : -1;
    const at = found < 0 ? column.length : found;
    const after = at > 0 ? column[at - 1].id : "";
    void change(task, { status, after }).catch(() => undefined);
  };

  const onKeyDown = (event: React.KeyboardEvent<HTMLDivElement>) => {
    const action = taskKeyAction(event);
    if (!action) return;
    event.preventDefault();
    if (action === "next" || action === "previous") {
      const at = ordered.findIndex((task) => task.id === pickedId);
      const next =
        ordered[Math.min(ordered.length - 1, Math.max(0, at + (action === "next" ? 1 : -1)))];
      if (next) {
        setPickedId(next.id);
        if (openId) setOpenId(next.id);
        root.current
          ?.querySelector(`[data-task-id="${CSS.escape(next.id)}"]`)
          ?.scrollIntoView({ block: "nearest" });
      }
    } else if (action === "open") {
      const picked = ordered.find((task) => task.id === pickedId);
      if (picked) open(picked);
    } else if (action === "close") {
      setOpenId(null);
    } else if (action === "new") {
      startTask();
    } else {
      const picked = ordered.find((task) => task.id === (openId ?? pickedId));
      if (!picked) return;
      setOpenId(picked.id);
      window.setTimeout(() => {
        root.current?.querySelector<HTMLElement>(`[data-task-field="${action}"] button`)?.click();
      }, 60);
    }
  };

  const filterGroups = [
    {
      label: "Assignee",
      value: filter.assignee,
      defaultValue: "",
      options: [
        { value: "", label: "Anyone" },
        { value: "me", label: "Me" },
        { value: "nobody", label: "No one" },
      ],
      onChange: (assignee: string) =>
        setFilter((previous) => ({ ...previous, assignee: assignee as TaskFilter["assignee"] })),
    },
    {
      label: "Priority",
      value: "",
      options: taskPriorities.map((priority) => ({
        value: priority,
        label: taskPriorityName(priority),
      })),
      picked: filter.priorities,
      onChange: () => undefined,
      onToggle: (value: string, on: boolean) =>
        setFilter((previous) => ({
          ...previous,
          priorities: on
            ? [...previous.priorities, value as TaskFilter["priorities"][number]]
            : previous.priorities.filter((item) => item !== value),
        })),
    },
    ...(data.labels.length
      ? [
          {
            label: "Labels",
            value: "",
            options: data.labels.map((label) => ({ value: label.id, label: label.name })),
            picked: filter.labels,
            onChange: () => undefined,
            onToggle: (value: string, on: boolean) =>
              setFilter((previous) => ({
                ...previous,
                labels: on
                  ? [...previous.labels, value]
                  : previous.labels.filter((item) => item !== value),
              })),
          },
        ]
      : []),
  ];

  const header = (
    <FramedBar
      start={
        <div className="w-72 min-w-0">
          <SearchField
            value={filter.query}
            onChange={(event) =>
              setFilter((previous) => ({ ...previous, query: event.target.value }))
            }
            placeholder={project ? `Search ${project.name}` : "Search tasks"}
            aria-label="Search tasks"
          />
        </div>
      }
    >
      <CollectionFilterMenu
        label="Filter tasks"
        groups={filterGroups}
        active={filterActive(filter)}
        onReset={() => setFilter((previous) => ({ ...noFilter, query: previous.query }))}
      />
      <CollectionSortMenu value={sort} options={sortOptions} onChange={setSort} />
      <ToolbarDivider />
      <IconButton label="List view" aria-pressed={!board} onClick={() => setLayout("list")}>
        <List />
      </IconButton>
      <IconButton label="Board view" aria-pressed={board} onClick={() => setLayout("grid")}>
        <Kanban />
      </IconButton>
      {projects.length ? (
        <>
          <ToolbarDivider />
          <Button variant="primary" icon={Plus} onClick={() => startTask()}>
            New task
          </Button>
        </>
      ) : null}
    </FramedBar>
  );

  const body = () => {
    if ((data.tasksError && !data.tasksReady) || (data.projectsError && !data.projectsReady))
      return (
        <ErrorState
          title="Tasks couldn't load"
          action={{ label: "Try again", onClick: data.retry }}
        />
      );
    if (!data.tasksReady || !data.projectsReady)
      return (
        <div className="px-2 pt-2">
          <ListRowSkeleton label="Projects" rows={10} state />
        </div>
      );
    if (!projects.length)
      return (
        <EmptyState
          title="No projects yet"
          line="A project is one GitHub repository and the tasks that go with it."
          action={{ label: "New project", onClick: () => setMakingProject(true) }}
        />
      );
    if (board)
      return (
        <TaskBoardView
          label={project?.name ?? "Projects"}
          tasks={visible.filter((task) => task.status !== "backlog")}
          done={closed?.filter((task) => task.status === "done") ?? []}
          doneCount={project?.done_count ?? closed?.length ?? 0}
          people={people}
          labels={data.labels}
          selectedId={openId}
          onOpen={open}
          onCreate={startTask}
          onMove={move}
          menu={menu}
        />
      );
    if (!visible.length && !filterActive(filter) && !filter.query && scope.kind !== "all")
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
        tasks={visible.filter((task) => task.status !== "backlog")}
        backlog={visible.filter((task) => task.status === "backlog")}
        closed={closed}
        closedMore={Boolean(closedPage?.next)}
        people={people}
        labels={data.labels}
        selectedId={openId ?? pickedId}
        onOpen={open}
        onCreate={startTask}
        onLoadClosed={(more) => void data.loadClosed(closedKey, more).catch(() => undefined)}
        menu={menu}
      />
    );
  };

  return (
    <div ref={root} className="contents" onKeyDown={onKeyDown}>
      <FramedPage
        autoSaveId="tasks"
        header={header}
        start={{
          id: "tasks-rail",
          label: "Resize the rail",
          width: 220,
          minWidth: 180,
          maxWidth: 320,
          keep: true,
          content: (
            <TasksRail
              scope={scope}
              projects={data.projects}
              onScope={(next) => {
                setScope(next);
                setPickedId(null);
              }}
              onNewProject={() => setMakingProject(true)}
            />
          ),
        }}
        end={
          openTask
            ? {
                id: "tasks-open",
                label: "Resize the task",
                width: 460,
                minWidth: 360,
                maxWidth: 640,
                content: (
                  <TaskPanel
                    key={openTask.id}
                    spaceId={spaceId}
                    task={openTask}
                    project={data.projects.find((item) => item.id === openTask.project_id)}
                    people={people}
                    labels={data.labels}
                    onUpdate={change}
                    onClose={() => setOpenId(null)}
                    onStep={step}
                    onOpenTask={open}
                    onAddSubtask={(parent) => startTask("todo", parent)}
                    menu={menu}
                  />
                ),
              }
            : null
        }
      >
        <main
          tabIndex={-1}
          aria-label="Projects"
          data-scope={scopeKey(scope)}
          className="min-h-0 min-w-0 flex-1 overflow-y-auto outline-none"
        >
          {body()}
        </main>
      </FramedPage>
      {creating ? (
        <NewTaskDialog
          spaceId={spaceId}
          start={creating}
          projects={data.projects}
          people={people}
          labels={data.labels}
          onClose={() => setCreating(null)}
          onCreated={(task) => {
            setPickedId(task.id);
            if (task.assignee_agent_id) giveToAgent(task);
            if (creating.parent) setOpenId(creating.parent.id);
          }}
        />
      ) : null}
      {makingProject ? (
        <NewProjectDialog
          spaceId={spaceId}
          onClose={() => setMakingProject(false)}
          onCreated={(made) => setScope({ kind: "project", id: made.id })}
        />
      ) : null}
      {dialog}
    </div>
  );
}
