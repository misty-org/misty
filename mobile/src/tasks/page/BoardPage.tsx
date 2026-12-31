import { isOwnView, sortedBy } from "@misty/work/tasks/taskDisplay";
import { columnGroups, statusGroup } from "@misty/work/tasks/taskGroups";
import { landing } from "@misty/work/tasks/taskMoves";
import type { SpaceTask } from "@misty/work/tasks/taskTypes";
import { filterCount } from "@misty/work/tasks/taskView";
import { TaskBoard } from "@misty-ui/mobile";
import { Archive } from "lucide-react-native";
import { useMemo } from "react";
import { changeTask } from "@/model/taskStore";
import { BoardItem } from "../TaskItem";
import { pickStatus } from "./ListPage";
import { useWasRead, type TasksPage } from "./useTasksPage";

/** The open view as columns. What was canceled isn't on it, as on the desktop. */
export function BoardPage({
  page,
  room,
  onArchiveAll,
}: {
  page: TasksPage;
  room: number;
  onArchiveAll: (tasks: readonly SpaceTask[]) => void;
}) {
  const { viewed, setup, team, picked, display, filter, view } = page;
  const { finished } = useWasRead();
  const columns = useMemo(() => {
    const kept = viewed.filter((task) => !task.archived_at);
    const triage = statusGroup(kept, "triage");
    return [
      ...(triage.tasks.length ? [triage] : []),
      ...(view.id === "active" ? [] : [statusGroup(kept, "backlog")]),
      ...(view.id === "backlog" ? [] : columnGroups(kept, setup)),
    ];
  }, [setup, view.id, viewed]);
  const doneOnce = columns.filter((column) => column.kind === "done").length === 1;
  const order = () => columns.flatMap((column) => column.tasks);
  // Not all of the finished tasks are read, but the team knows how many there are.
  const countOf = (kind: string | undefined, listed: number) =>
    kind === "done" &&
    team &&
    doneOnce &&
    !isOwnView(view.id) &&
    !filterCount(filter) &&
    !filter.query
      ? Math.max(team.done_count, listed)
      : listed;
  return (
    <TaskBoard
      label={team?.name ?? "Tasks"}
      room={room}
      sortedBy={sortedBy(display.sort)}
      columns={columns.map(({ key, title, kind, tasks }) => ({
        id: key,
        title,
        status: kind,
        items: tasks,
        count: countOf(kind, tasks.length),
        onAdd:
          kind === "done" || kind === "triage" || picked
            ? undefined
            : () => page.add({ status: kind, ...pickStatus(key) }),
        action:
          kind === "done" && finished && tasks.length && !picked
            ? { label: "Archive all completed", icon: Archive, onPress: () => onArchiveAll(tasks) }
            : undefined,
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
              const target = columns.find((item) => item.key === column);
              if (task && target)
                changeTask(id, {
                  ...target.change?.(task),
                  ...landing(task, target.tasks, before),
                });
            }
      }
    />
  );
}
