import { TurnTasks } from "@misty/ui";
import type { EngineTodo } from "@misty/work/runs/invocation_types";
import { showsTodos, todoTasks } from "@misty/work/turns/todo_tasks";

export function EngineTasks({
  todos,
  note,
  live,
}: {
  todos: EngineTodo[];
  note?: string;
  live: boolean;
}) {
  if (!showsTodos(todos, live)) return null;
  return <TurnTasks label="Tasks" head={note} tasks={todoTasks(todos, live)} />;
}
