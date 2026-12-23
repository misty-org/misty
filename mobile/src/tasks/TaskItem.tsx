import { dueState, dueWords } from "@misty/work/tasks/task_dates";
import { taskIsOpen, type SpaceTask } from "@misty/work/tasks/task_types";
import { TaskRow, type RowActions } from "@misty/ui-native";
import { useChats } from "@/model/chat_store";
import { useTasks } from "@/model/task_store";
import { TaskFace } from "./TaskFace";

/** A task's labels as the marks beside it. */
export const useTagsOf = (labelIds: readonly string[]) => {
  const labels = useTasks((state) => state.labels);
  return labels.filter((label) => labelIds.includes(label.id)).map(({ name, tone }) => ({ name, color: tone }));
};

/** A task as every list draws it. */
export function TaskItem({
  task,
  mine,
  ...presses
}: { task: SpaceTask; /** The list is only the person's own, so whose it is goes without saying. */ mine?: boolean; onPress: () => void; onLongPress?: () => void; onStatus?: () => void } & RowActions) {
  const labels = useTagsOf(task.label_ids);
  const assignee = useChats((state) => state.people.find((person) => person.id === task.assignee_user_id));
  const closed = !taskIsOpen(task);
  return (
    <TaskRow
      {...presses}
      taskKey={task.key}
      title={task.title}
      status={task.status}
      priority={task.priority}
      labels={labels}
      subtasks={task.subtask_count ? { done: task.subtasks_done, total: task.subtask_count } : undefined}
      due={task.due_on && dueWords(task.due_on, closed)}
      dueTone={dueState(task.due_on, closed)}
      assignee={assignee && !mine ? <TaskFace personId={assignee.id} /> : undefined}
      assigneeName={mine ? undefined : assignee?.name}
    />
  );
}
