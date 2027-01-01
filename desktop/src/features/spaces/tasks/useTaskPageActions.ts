import { useEffect, useRef } from "react";
import { notify } from "@misty-ui/desktop";
import { useShortcutHandler } from "@features/settings/shortcuts";
import type { TaskChipContext } from "./TaskFacts";
import { tasksAPI } from "./tasksApi";
import { failed } from "./taskErrors";
import { lastMadeIn } from "./taskScope";
import { noteRecent } from "./useTaskList";
import { taskLink } from "@misty/core/tasks/taskCopy";
import { landing, reschedule as rescheduled, undoing } from "@misty/core/tasks/taskMoves";
import { setChoice } from "@misty/core/tasks/taskFilters";
import { noFilter, type BaseSubject } from "@misty/core/tasks/taskView";
import {
  relationKind,
  type SpaceTeam,
  type SpaceTask,
  type TaskChange,
} from "@misty/core/tasks/taskTypes";
import { changeInto } from "@misty/core/tasks/taskGroups";
import { needsPriority } from "@misty/core/tasks/taskColumns";
import type { HeldChange, LinkPage, TasksPageState } from "./useTasksPageState";
import { looks } from "./taskDisplay";
import { groupSays, type ShownGroup, type TaskPageGroups } from "./useTaskPageGroups";

export type Press = { metaKey: boolean; ctrlKey: boolean; shiftKey: boolean };

/** How many changes ⌘Z can take back. */
const undoLimit = 50;

/** How one task is tied to another one, between their keys. */
const linkWords: Record<LinkPage, string> = {
  duplicate: "is a duplicate of",
  blocked_by: "is blocked by",
  blocks: "blocks",
  related: "is related to",
};

const tasksWord = (count: number) => (count === 1 ? "1 task" : `${count} tasks`);
const keysOf = (tasks: readonly SpaceTask[]) =>
  tasks.length === 1 ? tasks[0]!.key : tasksWord(tasks.length);

export function useTaskPageActions(s: TasksPageState, g: TaskPageGroups) {
  const { data, people, openId, pageId, findTask, setPicked } = s;
  const { ordered, groups } = g;
  useShortcutHandler("tasks.new", () => s.startTask(), s.mayAdd);
  useShortcutHandler("tasks.new_team", () => s.setMakingTeam(true), Boolean(s.maker));

  /** What to run to take the last changes back, the newest last. */
  const undos = useRef<(() => Promise<unknown>)[]>([]);
  const undo = () => {
    const back = undos.current.pop();
    if (!back) return false;
    void back().catch(() => undefined);
    return true;
  };
  const undoable = (back: () => Promise<unknown>) => {
    undos.current = [...undos.current.slice(1 - undoLimit), back];
    return {
      label: "Undo",
      onSelect: () => {
        if (!undos.current.includes(back)) return;
        undos.current = undos.current.filter((item) => item !== back);
        void back().catch(() => undefined);
      },
    };
  };

  /** Says what was done, with Undo there and on ⌘Z. */
  const did = (message: string, back: () => Promise<unknown>) => {
    const action = undoable(() => {
      notice.dismiss();
      return back().catch(failed("That couldn't be undone."));
    });
    const notice = notify({ message, action });
  };

  const save = (task: SpaceTask, next: TaskChange) =>
    data.update(task, next).then(
      (saved) => {
        noteRecent(saved.space_id, saved.id);
        s.setFetched((known) => (known[saved.id] ? { ...known, [saved.id]: saved } : known));
        return saved;
      },
      (error: unknown) => {
        failed("That change didn't save.")(error);
        throw error;
      },
    );
  const setupOf = (task: SpaceTask) => data.setups.find((item) => item.team_id === task.team_id);
  const waits = (task: SpaceTask, next: TaskChange) => needsPriority(task, next, setupOf(task));
  /** Keeps changes back until the priority their team asks for is picked. */
  const askPriority = (held: HeldChange[]) => {
    s.setHeld(held);
    s.setCommanding("priority");
  };
  /** Changes some tasks, each in its own way, and can take all of it back at once. */
  const changeAll = async (
    tasks: readonly SpaceTask[],
    changeOf: (task: SpaceTask) => TaskChange | undefined,
  ) => {
    const wanted = tasks.flatMap((task) => {
      const next = changeOf(task);
      return next ? [{ task, next, back: undoing(task, next, s.allKnown) }] : [];
    });
    const held = wanted.filter(({ task, next }) => waits(task, next));
    if (held.length) askPriority(held.map(({ task, next }) => ({ id: task.id, change: next })));
    const changes = wanted.filter((item) => !held.includes(item));
    if (!changes.length) return undefined;
    const saved = await Promise.all(changes.map(({ task, next }) => save(task, next)));
    return undoable(() => Promise.all(changes.map(({ back }, at) => save(saved[at]!, back))));
  };
  const change = async (task: SpaceTask, next: TaskChange) => {
    if (waits(task, next)) {
      askPriority([{ id: task.id, change: next }]);
      return task;
    }
    const back = undoing(task, next, s.allKnown);
    const saved = await save(task, next);
    // The text has its own undo, in the editor.
    if (next.description === undefined) undoable(() => save(saved, back));
    return saved;
  };
  const quietChange = (task: SpaceTask, next: TaskChange) =>
    void change(task, next).catch(() => undefined);

  const copy = (text: string, what: string) => {
    void navigator.clipboard.writeText(text).then(
      () => notify({ message: `${what} copied` }),
      () => notify({ message: `${what} couldn't be copied`, tone: "error" }),
    );
  };
  const letGo = (tasks: readonly SpaceTask[]) => {
    const gone = new Set(tasks.map((task) => task.id));
    if (openId && gone.has(openId)) s.setOpenId(null);
    if (pageId && gone.has(pageId)) s.setPageId(null);
    setPicked((previous) => previous.filter((id) => !gone.has(id)));
  };
  const remove = (tasks: readonly SpaceTask[]) => {
    const [only] = tasks;
    if (!only) return;
    void s.confirm({
      title: `Delete ${keysOf(tasks)}?`,
      what:
        tasks.length === 1
          ? `"${only.title}" and its comments go for good.`
          : "They and everything on them go for good.",
      onConfirm: async () => {
        await Promise.all(tasks.map((task) => tasksAPI.deleteTask(task.space_id, task.id)));
        letGo(tasks);
      },
    });
  };
  const archive = (tasks: readonly SpaceTask[], archived = true) =>
    changeAll(tasks, () => ({ archived })).then(
      (action) => {
        if (!action) return;
        if (archived) letGo(tasks);
        notify({ message: `${archived ? "Archived" : "Restored"} ${keysOf(tasks)}`, action });
      },
      () => undefined,
    );
  const moveTo = async (tasks: readonly SpaceTask[], teamId: string) => {
    const target = s.teams.find((team) => team.id === teamId);
    if (!target) return;
    const going = tasks.filter(
      (task) => task.team_id !== teamId && task.space_id === target.space_id,
    );
    if (going.length < tasks.filter((task) => task.team_id !== teamId).length)
      notify({ message: "A task can only move to a team in its own Space.", tone: "error" });
    if (!going.length) return;
    const send = (task: SpaceTask, to: string) =>
      tasksAPI.move(task.space_id, task.id, to).then((moved) => {
        data.place(moved);
        s.setFetched((known) => ({ ...known, [moved.id]: moved }));
        return moved;
      });
    try {
      const moved = await Promise.all(going.map((task) => send(task, teamId)));
      const action = undoable(() =>
        Promise.all(moved.map((task, at) => send(task, going[at]!.team_id))).catch(
          failed("The task couldn't be moved back."),
        ),
      );
      notify({ message: `Moved ${keysOf(going)} to ${target.name}`, action });
      return moved;
    } catch (error) {
      failed("The task couldn't be moved.")(error);
    }
  };

  /** Shows a task beside the list it is in. */
  const peek = (task: SpaceTask) => {
    noteRecent(task.space_id, task.id);
    s.setOpenId(task.id);
    s.setFocusId(task.id);
    s.setAnchor(task.id);
  };
  /** Opens a task as a page. */
  const open = (task: SpaceTask) => {
    noteRecent(task.space_id, task.id);
    s.setPageId(task.id);
    s.setOpenId(null);
    s.setFocusId(task.id);
    s.setAnchor(task.id);
  };
  /** Opens a task from another: where that one is, or as any other. */
  const follow = (task: SpaceTask) => (openId && !pageId ? peek(task) : open(task));
  const duplicate = (task: SpaceTask) =>
    void tasksAPI.duplicate(task.space_id, task.id).then((made) => {
      data.place(made);
      s.setFetched((known) => ({ ...known, [made.id]: made }));
      follow(made);
    }, failed("The task couldn't be copied."));
  const openById = (taskId: string, spaceId?: string) => {
    const known = findTask(taskId);
    if (known) {
      follow(known);
      return;
    }
    const from = spaceId ?? s.openTask?.space_id ?? s.pageTask?.space_id ?? s.spaces[0]?.id;
    if (!from) return;
    void tasksAPI.task(from, taskId).then(
      ({ task }) => {
        s.setFetched((previous) => ({ ...previous, [task.id]: task }));
        follow(task);
      },
      () => notify({ message: "That task couldn't be opened.", tone: "error" }),
    );
  };

  const query = new URLSearchParams(s.location.search);
  const linkedTask = query.get("task");
  const linkedPage = query.get("page") === "1";
  const linkedSpace = query.get("space") ?? undefined;
  const openLinked = useRef(openById);
  useEffect(() => {
    openLinked.current = openById;
  });
  const { consumeDestination, setPageId } = s;
  useEffect(() => {
    if (!linkedTask || !data.tasksReady) return;
    if (linkedPage) setPageId(linkedTask);
    openLinked.current(linkedTask, linkedSpace);
    consumeDestination();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [linkedTask, linkedPage, linkedSpace, data.tasksReady]);

  /** Makes a task with nothing but its title and what its group already says. */
  const add = async (title: string, preset: TaskChange, teamId: string) => {
    const target = s.teams.find((team) => team.id === teamId);
    if (!target) throw new Error("Pick a team first.");
    const seed = s.seedIn(target.space_id);
    const labels = new Set([...(seed.label_ids ?? []), ...(preset.label_ids ?? [])]);
    const made = await tasksAPI.createTask(target.space_id, {
      status: "todo",
      ...seed,
      ...preset,
      ...(labels.size ? { label_ids: [...labels] } : {}),
      team_id: target.id,
      title,
    });
    data.place(made);
    lastMadeIn.set(s.place, () => target.id);
    return made;
  };
  /** A task made in the dialog may not be in the open view, so it says where it went. */
  const madeNotice = (task: SpaceTask) =>
    notify({
      message: `${task.key} added`,
      action: { label: "Open", onSelect: () => open(task) },
    });
  const createSubtask = (parent: SpaceTask, title: string, description?: string) =>
    tasksAPI.createTask(parent.space_id, {
      team_id: parent.team_id,
      title,
      ...(description ? { description } : {}),
      status: parent.status === "backlog" ? "backlog" : "todo",
      parent_task_id: parent.id,
    });
  /** What a task starts with when it is made in a group, or nothing when none can be. */
  const presetOf = (
    group: ShownGroup,
    team: SpaceTeam | undefined = s.defaultTeam,
  ): TaskChange | undefined => {
    const parts = group.parts ?? [group];
    if (!team || parts.some(({ read, kind }) => read || kind === "canceled" || kind === "done"))
      return undefined;
    const preset = changeInto(parts, { space_id: team.space_id, label_ids: [] });
    const teamId = groupSays(group, "teamId");
    return preset && { ...preset, ...(teamId ? { team_id: teamId } : {}) };
  };

  const toggle = (task: SpaceTask) => {
    setPicked((previous) =>
      previous.includes(task.id) ? previous.filter((id) => id !== task.id) : [...previous, task.id],
    );
    s.setAnchor(task.id);
    s.setFocusId(task.id);
  };
  const pickTo = (task: SpaceTask) => {
    const from = ordered.findIndex((item) => item.id === s.anchor);
    const to = ordered.findIndex((item) => item.id === task.id);
    if (from < 0 || to < 0) return false;
    const [low, high] = from < to ? [from, to] : [to, from];
    setPicked((previous) => [
      ...new Set([...previous, ...ordered.slice(low, high + 1).map((item) => item.id)]),
    ]);
    return true;
  };
  /** A press on a row's checkbox. */
  const check = (task: SpaceTask, event: Press) => {
    if (!event.shiftKey || !pickTo(task)) toggle(task);
  };
  const press = (task: SpaceTask, event: Press) => {
    if (event.metaKey || event.ctrlKey) return toggle(task);
    if (event.shiftKey && pickTo(task)) return;
    setPicked([]);
    if (openId === task.id) s.setOpenId(null);
    else open(task);
  };
  const step = (direction: -1 | 1) => {
    const at = ordered.findIndex((task) => task.id === (pageId ?? openId ?? s.focusId));
    const next = ordered[Math.min(ordered.length - 1, Math.max(0, at + direction))];
    if (!next) return;
    s.setFocusId(next.id);
    follow(next);
  };

  /** A card dropped in a column, before another one or at the end. */
  const move = (taskId: string, groupKey: string, beforeId: string | null) => {
    const task = findTask(taskId);
    const target = groups
      .flatMap((group) => [group, ...(group.subs ?? [])])
      .find((group) => group.key === groupKey);
    if (!task || !target) return;
    const put = changeInto(target.parts ?? [target], task);
    const teamId = groupSays(target, "teamId");
    if (put && teamId && teamId !== task.team_id) {
      void moveTo([task], teamId).then((moved) => {
        if (moved?.[0] && Object.keys(put).length) quietChange(moved[0], put);
      });
      return;
    }
    if (!put) {
      notify({
        message:
          g.groupBy === "due" || g.subGroupBy === "due"
            ? `Pick a date to put ${task.key} under ${target.title}.`
            : `${task.key} can't go under ${target.title}.`,
      });
      return;
    }
    quietChange(task, {
      ...put,
      ...(s.display.sort.field === "manual" ? landing(task, target.tasks, beforeId) : {}),
    });
  };
  const reschedule = (task: SpaceTask, start: string, end: string) =>
    quietChange(task, rescheduled(task, start, end));

  /** Lists every task with one thing in common, such as a label, in the Space or a project. */
  const narrowTo = (subject: BaseSubject, value: string, projectId?: string) => {
    s.go(projectId ? { kind: "project", id: projectId } : { kind: "all" }, "all");
    looks.set(`${s.place}:${projectId ? `project:${projectId}` : "all"}:all`, (look) => ({
      ...look,
      filter: setChoice(noFilter, subject, value, true),
    }));
  };
  /** Brings a task back to the inbox later. */
  const remind = (tasks: readonly SpaceTask[], until: Date, words: string) =>
    void Promise.all(
      tasks.map((task) => tasksAPI.remindOf(task.space_id, task.id, until.toISOString())),
    ).then(
      () => notify({ message: `You'll be reminded ${words}` }),
      failed("The reminder couldn't be set."),
    );
  /** Ties a task to another one. Being a duplicate closes it. */
  const relate = (task: SpaceTask, other: SpaceTask, kind: LinkPage) =>
    void tasksAPI.addRelation(task.space_id, task.id, other.id, kind).then(
      () =>
        did(`${task.key} ${linkWords[kind]} ${other.key}`, async () => {
          const { relations } = await tasksAPI.task(task.space_id, task.id);
          const made = relations.find(
            (item) => relationKind(item) === kind && item.task.id === other.id,
          );
          if (made) await tasksAPI.removeRelation(task.space_id, task.id, made.id);
          if (kind === "duplicate") await save(task, { status: task.status });
        }),
      failed("That couldn't be saved."),
    );
  const markDuplicate = (task: SpaceTask, other: SpaceTask) => relate(task, other, "duplicate");

  /** Puts time for a task in the owner's calendar. */
  const plan = (task: SpaceTask) =>
    void import("@features/calendar")
      .then(({ planTask }) => planTask(task))
      .then(
        ({ when, undo: back }) => did(`Planned ${task.key} for ${when}`, back),
        failed("Time for it couldn't be planned."),
      );

  const pickedTasks = s.picked
    .map((id) => findTask(id))
    .filter((task): task is SpaceTask => Boolean(task));
  const focused = s.pageTask ?? findTask(s.hovered.current) ?? findTask(s.focusId) ?? s.openTask;
  /** What a command acts on: the picked tasks, or the one in hand. */
  const targets = pickedTasks.length ? pickedTasks : focused ? [focused] : [];
  const changeTargets = (
    tasks: readonly SpaceTask[],
    changeOf: (task: SpaceTask) => TaskChange | undefined,
  ) =>
    void changeAll(tasks, changeOf).then(
      (action) => {
        if (action && tasks.length > 1)
          notify({ message: `${tasksWord(tasks.length)} updated`, action });
      },
      () => undefined,
    );

  const fieldsOf = (task: SpaceTask) => setupOf(task)?.fields ?? [];
  const chips: TaskChipContext = {
    peopleOf: (task) => people.of(task.space_id),
    labelsOf: (task) => data.labels.filter((label) => label.space_id === task.space_id),
    setupOf,
    projects: s.work.projects,
    cycles: s.work.cycles,
    onChange: quietChange,
    onLabelMade: data.reloadLabels,
  };
  return {
    undo,
    did,
    change,
    quietChange,
    changeTargets,
    taskLink,
    copy,
    remove,
    archive,
    moveTo,
    open,
    peek,
    duplicate,
    openById,
    add,
    madeNotice,
    createSubtask,
    presetOf,
    toggle,
    check,
    press,
    step,
    move,
    reschedule,
    plan,
    narrowTo,
    remind,
    relate,
    markDuplicate,
    pickedTasks,
    focused,
    targets,
    fieldsOf,
    chips,
  };
}

export type TaskPageActions = ReturnType<typeof useTaskPageActions>;
