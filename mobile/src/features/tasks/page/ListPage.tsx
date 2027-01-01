import { statusChoiceChange } from "@misty/core/tasks/taskColumns";
import type { TaskDraft } from "@misty/core/tasks/taskDraft";
import { viewListsFinished } from "@misty/core/tasks/taskDisplay";
import { taskGroups, type TaskGroup } from "@misty/core/tasks/taskGroups";
import { taskIsOpen, type SpaceTask } from "@misty/core/tasks/taskTypes";
import { Button, PaneLoading, SwipeRow, TaskGroupHeading } from "@misty-ui/mobile";
import { useShallow } from "zustand/react/shallow";
import { Archive, Check, Ellipsis, Plus, RotateCcw } from "lucide-react-native";
import { useMemo, useRef, useEffect, type ReactElement } from "react";
import { FlatList, RefreshControl, type FlatListInstance } from "react-native";
import { reasonOf } from "@/state/reason";
import { me } from "@/state/chatStore";
import {
  changeTask,
  isActive,
  isWholeSpace,
  teamsOf,
  useTaskPeople,
  useTasks,
} from "@/state/taskStore";
import { useOpened } from "@/app/shell/opened";
import { TaskItem } from "../TaskItem";
import { usePlanning } from "./usePlanning";
import { useWasRead, type TasksPage } from "./useTasksPage";

type Row =
  | { type: "group"; id: string; group: TaskGroup; open: boolean }
  | { type: "task"; id: string; task: SpaceTask; depth: number }
  | { type: "more" | "wait"; id: string };

const deepest = 6;

/** The groups of the open view. Finished and archived tasks start folded, so `folded` keeps what was turned the other way. */
export function useListGroups({ viewed, display, setup, scope, view }: TasksPage) {
  const teams = useTasks((state) => state.teams);
  const projects = useTasks((state) => state.projects);
  const labels = useTasks((state) => state.labels);
  const { cycles } = usePlanning();
  const { members } = useTaskPeople();
  const read = useWasRead();
  const { groupBy, folded } = display;
  return useMemo(() => {
    const isOpen = (group: TaskGroup) => folded.includes(group.key) === Boolean(group.read);
    const waits = (group: TaskGroup) =>
      Boolean(group.read) && !(group.read === "archived" ? read.archived : read.finished);
    const groups = taskGroups(viewed, groupBy, {
      teams: teamsOf(scope, teams),
      labels: labels.filter(
        (label) =>
          label.space_id ===
          (isWholeSpace(scope) ? scope : teams.find((team) => team.id === scope)?.space_id),
      ),
      projects,
      cycles,
      members,
      me,
      setup,
    });
    return {
      groups: viewListsFinished(view.id) ? groups : groups.filter((group) => !group.read),
      isOpen,
      waits,
      more: read.more,
    };
  }, [
    cycles,
    folded,
    groupBy,
    labels,
    members,
    projects,
    read.archived,
    read.finished,
    read.more,
    scope,
    setup,
    teams,
    view.id,
    viewed,
  ]);
}

/** Tasks under headings that fold, with a task's subtasks under it once it is opened. */
export function ListPage({
  page,
  grouped: { groups, isOpen, waits, more },
  header,
  empty,
  returns,
  refreshing,
  onRefresh,
  onArchiveAll,
  room,
}: {
  page: TasksPage;
  grouped: ReturnType<typeof useListGroups>;
  header: ReactElement;
  /** Shown when no group has a task. */
  empty: ReactElement;
  returns: number;
  refreshing: boolean;
  onRefresh: () => void;
  onArchiveAll: (tasks: readonly SpaceTask[]) => void;
  room: number;
}) {
  const {
    ready,
    problem,
    tasks: known,
    teams,
    projects,
    cycles,
    load,
    loadFinished,
    loadArchived,
    changeDisplay,
  } = useTasks(
    useShallow((state) => ({
      ready: state.ready,
      problem: state.problem,
      tasks: state.tasks,
      teams: state.teams,
      projects: state.projects,
      cycles: state.cycles,
      load: state.load,
      loadFinished: state.loadFinished,
      loadArchived: state.loadArchived,
      changeDisplay: state.changeDisplay,
    })),
  );
  const { display, scope, picked } = page;
  const opened = useOpened();
  const list = useRef<FlatListInstance>(null);
  useEffect(() => {
    list.current?.scrollToOffset({ offset: 0 });
  }, [returns, scope, page.view.id]);
  const parts = useMemo(() => {
    const byParent = new Map<string, SpaceTask[]>();
    for (const task of known) {
      if (!task.parent_task_id || task.archived_at) continue;
      let children = byParent.get(task.parent_task_id);
      if (!children) {
        children = [];
        byParent.set(task.parent_task_id, children);
      }
      children.push(task);
    }
    return byParent;
  }, [known]);

  const rows = useMemo(() => {
    const under = (task: SpaceTask, path: string, depth: number): Row[] => [
      { type: "task", id: `${path}/${task.id}`, task, depth },
      ...(display.expanded.includes(task.id) && depth < deepest
        ? [...(parts.get(task.id) ?? [])]
            .sort((a, b) => a.number - b.number)
            .flatMap((child) => under(child, `${path}/${task.id}`, depth + 1))
        : []),
    ];
    // A heading with nothing under it is left out, unless what it holds was never asked for.
    const shown = groups.filter((group) => group.tasks.length || waits(group));
    const lastFinished = shown.findLast((group) => group.read === "finished" && isOpen(group))?.key;
    return shown.flatMap((group): Row[] => {
      const open = isOpen(group);
      const heading: Row = { type: "group", id: group.key, group, open };
      if (!open) return [heading];
      return [
        heading,
        ...group.tasks.flatMap((task) => under(task, group.key, 0)),
        ...(waits(group) && !problem
          ? [{ type: "wait" as const, id: `${group.key}/wait` }]
          : more && group.key === lastFinished
            ? [{ type: "more" as const, id: `${group.key}/more` }]
            : []),
      ];
    });
  }, [display.expanded, groups, isOpen, more, parts, problem, waits]);
  const nothing = !groups.some((group) => group.tasks.length);
  const unread = groups.some((group) => group.read && isOpen(group) && waits(group));

  // An open group of finished or archived tasks reads them, also when it was left open the last time.
  const wants = groups
    .filter((group) => isOpen(group) && waits(group))
    .map((group) => group.read)
    .join(" ");
  useEffect(() => {
    if (!ready) return;
    if (wants.includes("finished")) void loadFinished();
    if (wants.includes("archived")) void loadArchived();
  }, [loadArchived, loadFinished, ready, scope, wants]);

  const flip = (key: "folded" | "expanded", id: string) =>
    changeDisplay({
      [key]: display[key].includes(id)
        ? display[key].filter((item) => item !== id)
        : [...display[key], id],
    });
  const expand = (task: SpaceTask) => {
    flip("expanded", task.id);
    // Finished ones aren't on the list yet.
    if (
      !display.expanded.includes(task.id) &&
      (parts.get(task.id)?.length ?? 0) < task.subtask_count
    )
      void useTasks
        .getState()
        .read(task.id, task.space_id)
        .catch((reason) => useTasks.setState({ problem: reasonOf(reason) }));
  };
  const order = () => rows.flatMap((row) => (row.type === "task" ? row.task : []));

  /** What a new task under a heading starts with. */
  const startOf = (group: TaskGroup): Partial<TaskDraft> | undefined => {
    // Triage holds what others ask of a team.
    if (group.read || group.kind === "triage") return undefined;
    if (group.teamId) return { team_id: group.teamId };
    if (group.key === "none") return {};
    if (group.kind) return { status: group.kind, ...pickStatus(group.key) };
    const { priority, assignee_user_id, label_ids, due_on, project_id, milestone_id, cycle_id } =
      group.change?.({ space_id: page.team?.space_id ?? "", label_ids: [] }) ?? {};
    if (priority) return { priority };
    if (label_ids) return { label_ids };
    if (assignee_user_id !== undefined) return { assignee_user_id: assignee_user_id || undefined };
    if (due_on !== undefined) return { due_on: due_on || undefined };
    if (project_id === undefined && milestone_id === undefined && cycle_id === undefined)
      return undefined;
    const project = projects.find(
      (item) =>
        item.id === project_id ||
        item.milestones.some((milestone) => milestone.id === milestone_id),
    );
    const cycle = cycles.find((item) => item.id === cycle_id);
    const teamId =
      cycle?.team_id ??
      (isWholeSpace(scope)
        ? project?.team_ids.find((id) => teams.some((team) => team.id === id && isActive(team)))
        : undefined);
    return {
      ...(teamId ? { team_id: teamId } : {}),
      project_id: project?.id,
      milestone_id: milestone_id || undefined,
      cycle_id: cycle?.id,
    };
  };
  const actionOf = (group: TaskGroup) => {
    if (picked) return undefined;
    if (group.read === "finished" && group.key !== "canceled" && group.tasks.length)
      return {
        label: "Archive all completed",
        icon: Archive,
        onPress: () => onArchiveAll(group.tasks),
      };
    const start = startOf(group);
    return start && { label: "Add task", icon: Plus, onPress: () => page.add(start) };
  };

  const extraData = useMemo(
    () => ({ picked, leftOut: page.leftOut, opened }),
    [picked, page.leftOut, opened],
  );

  return (
    <FlatList
      ref={list}
      data={ready ? rows : []}
      keyExtractor={(row) => `${row.type}-${row.id}`}
      extraData={extraData}
      initialNumToRender={16}
      maxToRenderPerBatch={12}
      windowSize={11}
      keyboardShouldPersistTaps="handled"
      keyboardDismissMode="on-drag"
      className="flex-1"
      contentContainerStyle={{ paddingBottom: room, flexGrow: 1 }}
      refreshControl={<RefreshControl refreshing={refreshing} onRefresh={onRefresh} />}
      ListHeaderComponent={
        <>
          {header}
          {ready && nothing && !unread ? empty : null}
        </>
      }
      ListEmptyComponent={
        ready ? undefined : (
          <PaneLoading label="Reading your tasks" problem={problem} onRetry={() => void load()} />
        )
      }
      renderItem={({ item }) => {
        if (item.type === "wait") return <PaneLoading label="Reading them" />;
        if (item.type === "more")
          return (
            <Button
              variant="quiet"
              label="Show more"
              className="mx-3 my-1 self-start"
              onPress={() => void loadFinished(true)}
            />
          );
        if (item.type === "group")
          return (
            <TaskGroupHeading
              title={item.group.title}
              count={waits(item.group) ? undefined : item.group.tasks.length}
              open={item.open}
              onToggle={() => flip("folded", item.group.key)}
              action={actionOf(item.group)}
            />
          );
        const { task, depth } = item;
        const row = {
          ...page.leftOut,
          task,
          depth,
          active: opened.is("Task", { id: task.id }),
          onPress: () => page.press(task, order()),
          ...(task.subtask_count && depth < deepest
            ? { expanded: display.expanded.includes(task.id), onExpand: () => expand(task) }
            : {}),
        };
        if (picked) return <TaskItem {...row} checked={picked.includes(task.id)} />;
        return (
          <SwipeRow
            actions={[
              { label: "More", icon: Ellipsis, onPress: () => page.hold(task.id) },
              taskIsOpen(task)
                ? {
                    label: "Done",
                    icon: Check,
                    onPress: () => changeTask(task.id, { status: "done" }),
                  }
                : {
                    label: "Reopen",
                    icon: RotateCcw,
                    onPress: () => changeTask(task.id, { status: "todo" }),
                  },
            ]}
          >
            {(rowActions) => (
              <TaskItem
                {...rowActions}
                {...row}
                onLongPress={() => page.hold(task.id)}
                onStatus={() => page.hold(task.id, "status")}
              />
            )}
          </SwipeRow>
        );
      }}
    />
  );
}

/** The column a heading stands for, as a new task keeps it. */
export function pickStatus(key: string): Pick<Partial<TaskDraft>, "status" | "column_id"> {
  const { status, column_id } = statusChoiceChange(key);
  return { ...(status ? { status } : {}), ...(column_id ? { column_id } : {}) };
}
