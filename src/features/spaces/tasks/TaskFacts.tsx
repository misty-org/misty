import type { TaskFacts } from "@misty/ui";
import { TaskFace, type TaskPeople } from "./TaskFace";
import type { SpaceTask, TaskLabel } from "./task_types";

const dueFormat = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" });

export function shortDue(due?: string) {
  if (!due) return undefined;
  const [year, month, day] = due.split("-").map(Number);
  return dueFormat.format(new Date(year, month - 1, day));
}

export function taskFacts(task: SpaceTask, people: TaskPeople, labels: TaskLabel[]): TaskFacts {
  const pullRequest = task.pull_requests[0];
  return {
    taskKey: task.key,
    title: task.title,
    priority: task.priority,
    subtasks: task.subtask_count
      ? { done: task.subtasks_done, total: task.subtask_count }
      : undefined,
    labels: task.label_ids
      .map((id) => labels.find((label) => label.id === id))
      .filter((label): label is TaskLabel => Boolean(label))
      .map((label) => ({ name: label.name, color: label.tone })),
    pullRequest: pullRequest
      ? {
          number: pullRequest.number,
          state: pullRequest.state,
          label: pullRequest.title || undefined,
        }
      : undefined,
    assignee: <TaskFace task={task} people={people} />,
    due: shortDue(task.due_on),
  };
}
