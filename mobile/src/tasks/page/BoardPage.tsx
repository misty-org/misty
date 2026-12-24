import { sortedBy } from "@misty/work/tasks/task_display";
import { columnGroups } from "@misty/work/tasks/task_groups";
import { columnMove } from "@misty/work/tasks/task_moves";
import type { SpaceTask } from "@misty/work/tasks/task_types";
import { filterCount } from "@misty/work/tasks/task_view";
import { TaskBoard } from "@misty/ui-native";
import { Archive } from "lucide-react-native";
import { useMemo } from "react";
import { changeTask } from "@/model/task_store";
import { BoardItem } from "../TaskItem";
import { pickStatus } from "./ListPage";
import { useWasRead, type TasksPage } from "./use_tasks_page";

/** The open view as columns. The backlog and what was canceled aren't on it, as on the desktop. */
export function BoardPage({ page, room, onArchiveAll }: { page: TasksPage; room: number; onArchiveAll: (tasks: readonly SpaceTask[]) => void }) {
  const { viewed, setup, project, picked, display, filter } = page;
  const { finished } = useWasRead();
  const columns = useMemo(() => columnGroups(viewed.filter((task) => !task.archived_at), setup), [setup, viewed]);
  const doneOnce = columns.filter((column) => column.kind === "done").length === 1;
  const order = () => columns.flatMap((column) => column.tasks);
  // Not all of the finished tasks are read, but the project knows how many there are.
  const countOf = (kind: string, listed: number) => (kind === "done" && project && doneOnce && !filterCount(filter) && !filter.query ? Math.max(project.done_count, listed) : listed);
  return (
    <TaskBoard
      label={project?.name ?? "Tasks"}
      room={room}
      sortedBy={sortedBy(display.sort)}
      columns={columns.map(({ key, title, kind, tasks }) => ({
        id: key,
        title,
        status: kind,
        items: tasks,
        count: countOf(kind, tasks.length),
        onAdd: kind === "done" || picked ? undefined : () => page.add({ status: kind, ...pickStatus(key) }),
        action: kind === "done" && finished && tasks.length && !picked ? { label: "Archive all completed", icon: Archive, onPress: () => onArchiveAll(tasks) } : undefined,
      }))}
      renderCard={(task) => (
        <BoardItem
          {...page.leftOut}
          task={task}
          checked={picked?.includes(task.id)}
          onPress={() => page.press(task, order())}
          accessibilityActions={picked ? undefined : [{ name: "more", label: "More" }]}
          onAccessibilityAction={() => page.hold(task.id)}
        />
      )}
      onHold={picked ? undefined : (id) => page.hold(id)}
      onMove={
        picked
          ? undefined
          : (id, column, before) => {
              const task = viewed.find((item) => item.id === id);
              if (task) changeTask(id, columnMove(task, column, columns.find((item) => item.key === column)?.tasks ?? [], before));
            }
      }
    />
  );
}
