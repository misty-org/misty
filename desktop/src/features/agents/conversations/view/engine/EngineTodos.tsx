import { TurnTasks } from "@misty-ui/desktop";
import type { EngineTodo } from "@misty/work/runs/invocationTypes";
import { showsTodos, todoTasks } from "@misty/work/turns/todoTasks";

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
