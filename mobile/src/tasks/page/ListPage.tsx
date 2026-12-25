import { statusChoiceChange } from "@misty/work/tasks/task_columns";
import type { TaskDraft } from "@misty/work/tasks/task_draft";
import { taskGroups, type TaskGroup } from "@misty/work/tasks/task_groups";
import { taskIsOpen, type SpaceTask } from "@misty/work/tasks/task_types";
import { Button, PaneLoading, SwipeRow, TaskGroupHeading } from "@misty/ui-native";
import { Archive, Check, Ellipsis, Plus, RotateCcw } from "lucide-react-native";
import { useMemo, useRef, useEffect, type ReactElement } from "react";
import { FlatList, RefreshControl, type FlatListInstance } from "react-native";
import { reasonOf } from "@/model/reason";
import { changeTask, isActive, useTasks } from "@/model/task_store";
import { useOpened } from "@/shell/opened";
import { TaskItem } from "../TaskItem";
import { useWasRead, type TasksPage } from "./use_tasks_page";

type Row =
  | { type: "group"; id: string; group: TaskGroup; open: boolean }
  | { type: "task"; id: string; task: SpaceTask; depth: number }
  | { type: "more" | "wait"; id: string };

const deepest = 6;

/** The groups of the open view. Finished and archived tasks start folded, so `folded` keeps what was turned the other way. */
export function useListGroups({ viewed, display, setup, scope }: TasksPage) {
  const projects = useTasks((state) => state.projects);
  const read = useWasRead();
  const { groupBy, folded } = display;
  return useMemo(() => {
    const isOpen = (group: TaskGroup) => folded.includes(group.key) === Boolean(group.read);
    const waits = (group: TaskGroup) => Boolean(group.read) && !(group.read === "archived" ? read.archived : read.finished);
    return { groups: taskGroups(viewed, groupBy, projects.filter(isActive), scope === setup?.project_id ? setup : undefined), isOpen, waits, more: read.more };
  }, [folded, groupBy, projects, read.archived, read.finished, read.more, scope, setup, viewed]);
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
  const { ready, problem, tasks: known, load, loadFinished, loadArchived, changeDisplay } = useTasks();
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
      byParent.set(task.parent_task_id, [...(byParent.get(task.parent_task_id) ?? []), task]);
    }
    return byParent;
  }, [known]);

  const rows = useMemo(() => {
    const under = (task: SpaceTask, path: string, depth: number): Row[] => [
      { type: "task", id: `${path}/${task.id}`, task, depth },
      ...(display.expanded.includes(task.id) && depth < deepest ? [...(parts.get(task.id) ?? [])].sort((a, b) => a.number - b.number).flatMap((child) => under(child, `${path}/${task.id}`, depth + 1)) : []),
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
        ...(waits(group) && !problem ? [{ type: "wait" as const, id: `${group.key}/wait` }] : more && group.key === lastFinished ? [{ type: "more" as const, id: `${group.key}/more` }] : []),
      ];
    });
  }, [display.expanded, groups, isOpen, more, parts, problem, waits]);
  const nothing = !groups.some((group) => group.tasks.length);
  const unread = groups.some((group) => group.read && isOpen(group) && waits(group));

  // An open group of finished or archived tasks reads them, also when it was left open the last time.
  const wants = groups.filter((group) => isOpen(group) && waits(group)).map((group) => group.read).join(" ");
  useEffect(() => {
    if (!ready) return;
    if (wants.includes("finished")) void loadFinished();
    if (wants.includes("archived")) void loadArchived();
  }, [loadArchived, loadFinished, ready, scope, wants]);

  const flip = (key: "folded" | "expanded", id: string) => changeDisplay({ [key]: display[key].includes(id) ? display[key].filter((item) => item !== id) : [...display[key], id] });
  const expand = (task: SpaceTask) => {
    flip("expanded", task.id);
    // Finished ones aren't on the list yet.
    if (!display.expanded.includes(task.id) && (parts.get(task.id)?.length ?? 0) < task.subtask_count)
      void useTasks.getState().read(task.id, task.space_id).catch((reason) => useTasks.setState({ problem: reasonOf(reason) }));
  };
  const order = () => rows.flatMap((row) => (row.type === "task" ? row.task : []));

  /** What a new task under a heading starts with. */
  const startOf = (group: TaskGroup): Partial<TaskDraft> | undefined => {
    if (group.read || group.key.startsWith("due:")) return undefined;
    if (group.key.startsWith("project:")) return { project_id: group.key.slice(8) };
    if (group.key === "backlog" && !page.project) return undefined;
    const status = page.setup?.columns.find((column) => column.id === group.key)?.kind;
    return { ...(status ? { status } : {}), ...pickStatus(group.key) };
  };
  const actionOf = (group: TaskGroup) => {
    if (picked) return undefined;
    if (group.read === "finished" && group.key !== "canceled" && group.tasks.length) return { label: "Archive all completed", icon: Archive, onPress: () => onArchiveAll(group.tasks) };
    const start = startOf(group);
    return start && { label: "Add task", icon: Plus, onPress: () => page.add(start) };
  };

  return (
    <FlatList
      ref={list}
      data={ready ? rows : []}
      keyExtractor={(row) => `${row.type}-${row.id}`}
      extraData={page}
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
      ListEmptyComponent={ready ? undefined : <PaneLoading label="Reading your tasks" problem={problem} onRetry={() => void load()} />}
      renderItem={({ item }) => {
        if (item.type === "wait") return <PaneLoading label="Reading them" />;
        if (item.type === "more") return <Button variant="quiet" label="Show more" className="mx-3 my-1 self-start" onPress={() => void loadFinished(true)} />;
        if (item.type === "group")
          return <TaskGroupHeading title={item.group.title} count={waits(item.group) ? undefined : item.group.tasks.length} open={item.open} onToggle={() => flip("folded", item.group.key)} action={actionOf(item.group)} />;
        const { task, depth } = item;
        const row = {
          ...page.leftOut,
          task,
          depth,
          active: opened.is("Task", { id: task.id }),
          onPress: () => page.press(task, order()),
          ...(task.subtask_count && depth < deepest ? { expanded: display.expanded.includes(task.id), onExpand: () => expand(task) } : {}),
        };
        if (picked) return <TaskItem {...row} checked={picked.includes(task.id)} />;
        return (
          <SwipeRow
            actions={[
              { label: "More", icon: Ellipsis, onPress: () => page.hold(task.id) },
              taskIsOpen(task)
                ? { label: "Done", icon: Check, onPress: () => changeTask(task.id, { status: "done" }) }
                : { label: "Reopen", icon: RotateCcw, onPress: () => changeTask(task.id, { status: "todo" }) },
            ]}
          >
            {(rowActions) => <TaskItem {...rowActions} {...row} onLongPress={() => page.hold(task.id)} onStatus={() => page.hold(task.id, "status")} />}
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
