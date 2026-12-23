import { TaskRow, type RowActions } from "@misty/ui-native";
import { useChats } from "@/model/chat_store";
import { isOpen, taskKey, useTasks } from "@/model/task_store";
import type { Task } from "@/model/task_types";
import { TaskFace } from "./TaskFace";
import { dueTone, dueWords } from "./due";

/** A task as every list draws it. */
export function TaskItem({
  task,
  mine,
  ...presses
}: { task: Task; /** The list is only the person's own, so whose it is goes without saying. */ mine?: boolean; onPress: () => void; onLongPress?: () => void; onStatus?: () => void } & RowActions) {
  const projects = useTasks((state) => state.projects);
  const labels = useTasks((state) => state.labels);
  const tasks = useTasks((state) => state.tasks);
  const assignee = useChats((state) => state.people.find((person) => person.id === task.assigneeId));
  const parts = tasks.filter((item) => item.parentId === task.id && item.status !== "canceled" && !item.archived);
  const open = isOpen(task);
  return (
    <TaskRow
      {...presses}
      taskKey={taskKey(task, projects)}
      title={task.title}
      status={task.status}
      priority={task.priority}
      labels={labels.filter((label) => task.labelIds.includes(label.id))}
      subtasks={parts.length ? { done: parts.filter((item) => item.status === "done").length, total: parts.length } : undefined}
      due={task.dueOn && dueWords(task.dueOn, open)}
      dueTone={task.dueOn ? dueTone(task.dueOn, open) : undefined}
      assignee={assignee && !mine ? <TaskFace personId={assignee.id} /> : undefined}
      assigneeName={mine ? undefined : assignee?.name}
    />
  );
}
