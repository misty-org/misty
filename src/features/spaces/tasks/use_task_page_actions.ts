import { useEffect, useRef } from "react";
import { notify } from "@misty/ui";
import { useShortcutHandler } from "@/features/shortcuts";
import { startAgentOnTask } from "./agent_work";
import type { TaskChipContext } from "./TaskFacts";
import { sortTasks } from "./task_view";
import { tasksAPI } from "./tasks_api";
import { statusChoiceChange } from "./task_columns";
import { type SpaceTask, type TaskChange } from "./task_types";
import type { TasksPageState } from "./use_tasks_page_state";
import type { TaskPageGroups } from "./use_task_page_groups";

type Press = { metaKey: boolean; ctrlKey: boolean; shiftKey: boolean };

export function useTaskPageActions(s: TasksPageState, g: TaskPageGroups) {
  const {
    data,
    people,
    confirm,
    openId,
    setOpenId,
    pageId,
    setPageId,
    focusId,
    setFocusId,
    picked,
    setPicked,
    anchor,
    setAnchor,
    setFetched,
    setMakingProject,
    location,
    navigate,
    linkedTask,
    linkedPage,
    project,
    projectSetup,
    findTask,
    defaultProject,
    startTask,
    spaceId,
  } = s;
  const { boardColumns, ordered } = g;
  useShortcutHandler("tasks.new", () => startTask(), Boolean(defaultProject));
  useShortcutHandler("tasks.new_project", () => setMakingProject(true), true);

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
  const quietChange = (task: SpaceTask, next: TaskChange) =>
    void change(task, next).catch(() => undefined);
  const taskLink = (task: SpaceTask) =>
    `misty://open/spaces/${encodeURIComponent(spaceId)}/tasks?task=${encodeURIComponent(task.id)}`;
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
        await tasksAPI.deleteTask(spaceId, task.id);
        if (openId === task.id) setOpenId(null);
        if (pageId === task.id) setPageId(null);
      },
    });
  const moveTo = (task: SpaceTask, projectId: string) =>
    void tasksAPI.move(spaceId, task.id, projectId).then(
      (moved) => {
        setFetched((previous) => ({ ...previous, [moved.id]: moved }));
        notify({ message: `Moved to ${moved.key}` });
      },
      (error: unknown) =>
        notify({
          message: error instanceof Error ? error.message : "The task couldn't be moved.",
          tone: "error",
        }),
    );
  const open = (task: SpaceTask) => {
    setOpenId(task.id);
    setFocusId(task.id);
    setAnchor(task.id);
  };
  const duplicate = (task: SpaceTask) =>
    void tasksAPI.duplicate(spaceId, task.id).then(
      (made) => {
        setFetched((previous) => ({ ...previous, [made.id]: made }));
        open(made);
      },
      (error: unknown) =>
        notify({
          message: error instanceof Error ? error.message : "The task couldn't be copied.",
          tone: "error",
        }),
    );
  const openById = (taskId: string) => {
    const known = findTask(taskId);
    if (known) {
      if (pageId) setPageId(known.id);
      else open(known);
      return;
    }
    void tasksAPI.task(spaceId, taskId).then(
      (detail) => {
        setFetched((previous) => ({ ...previous, [detail.task.id]: detail.task }));
        if (pageId) setPageId(detail.task.id);
        else open(detail.task);
      },
      () => notify({ message: "That task couldn't be opened.", tone: "error" }),
    );
  };
  const openLinkedRef = useRef(openById);
  useEffect(() => {
    openLinkedRef.current = openById;
  });
  useEffect(() => {
    if (!linkedTask || !data.tasksReady) return;
    if (linkedPage) setPageId(linkedTask);
    openLinkedRef.current(linkedTask);
    navigate(location.pathname, { replace: true });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [linkedTask, linkedPage, data.tasksReady]);
  const createSubtask = (parent: SpaceTask, title: string) =>
    tasksAPI.createTask(spaceId, {
      project_id: parent.project_id,
      title,
      status: parent.status === "backlog" ? "backlog" : "todo",
      parent_task_id: parent.id,
    });

  const press = (task: SpaceTask, event: Press) => {
    if (event.metaKey || event.ctrlKey) {
      setPicked((previous) =>
        previous.includes(task.id)
          ? previous.filter((id) => id !== task.id)
          : [...previous, task.id],
      );
      setAnchor(task.id);
      return;
    }
    if (event.shiftKey && anchor) {
      const from = ordered.findIndex((item) => item.id === anchor);
      const to = ordered.findIndex((item) => item.id === task.id);
      if (from >= 0 && to >= 0) {
        const [low, high] = from < to ? [from, to] : [to, from];
        setPicked(ordered.slice(low, high + 1).map((item) => item.id));
        return;
      }
    }
    setPicked([]);
    if (openId === task.id) setOpenId(null);
    else open(task);
  };
  const step = (direction: -1 | 1) => {
    const at = ordered.findIndex((task) => task.id === (pageId ?? openId ?? focusId));
    const next = ordered[Math.min(ordered.length - 1, Math.max(0, at + direction))];
    if (!next) return;
    setFocusId(next.id);
    if (pageId) setPageId(next.id);
    else open(next);
  };
  const move = (taskId: string, columnId: string, beforeId: string | null) => {
    const task = findTask(taskId);
    if (!task) return;
    const column = boardColumns.find((item) => item.id === columnId);
    const siblings = sortTasks(
      (column?.tasks ?? []).filter((item) => item.id !== taskId),
      { field: "manual", descending: false },
    );
    const found = beforeId ? siblings.findIndex((item) => item.id === beforeId) : -1;
    const at = found < 0 ? siblings.length : found;
    const after = at > 0 ? siblings[at - 1].id : "";
    void change(task, { ...statusChoiceChange(columnId), after }).catch(() =>
      notify({ message: "Could not move task. Please try again.", tone: "error" }),
    );
  };
  const reschedule = (task: SpaceTask, start: string, end: string) =>
    quietChange(task, {
      ...(task.start_on || start !== end ? { start_on: start } : {}),
      due_on: end,
    });

  const pickedTasks = picked
    .map((id) => findTask(id))
    .filter((task): task is SpaceTask => Boolean(task));
  const bulk = (next: TaskChange) =>
    void Promise.all(pickedTasks.map((task) => change(task, next))).then(
      () => {
        notify({
          message: `${pickedTasks.length} ${pickedTasks.length === 1 ? "task" : "tasks"} updated`,
        });
        setPicked([]);
      },
      () => undefined,
    );
  const bulkDelete = () =>
    void confirm({
      title: `Delete ${pickedTasks.length} ${pickedTasks.length === 1 ? "task" : "tasks"}?`,
      what: "They and everything on them go for good.",
      onConfirm: async () => {
        await Promise.all(pickedTasks.map((task) => tasksAPI.deleteTask(spaceId, task.id)));
        setPicked([]);
      },
    });

  const scopeFields = project
    ? (projectSetup?.fields ?? [])
    : data.setups.flatMap((item) => item.fields);
  const fieldsOf = (task: SpaceTask) =>
    data.setups.find((item) => item.project_id === task.project_id)?.fields ?? [];
  const chips: TaskChipContext = {
    spaceId,
    people,
    labels: data.labels,
    setups: data.setups,
    onChange: quietChange,
    onLabelMade: () => void data.reloadLabels(),
  };
  return {
    giveToAgent,
    change,
    quietChange,
    taskLink,
    copy,
    remove,
    moveTo,
    open,
    duplicate,
    openById,
    openLinkedRef,
    createSubtask,
    press,
    step,
    move,
    reschedule,
    pickedTasks,
    bulk,
    bulkDelete,
    scopeFields,
    fieldsOf,
    chips,
  };
}

export type TaskPageActions = ReturnType<typeof useTaskPageActions>;
