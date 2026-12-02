import { TurnTasks, type TurnTaskState } from "@misty/ui";
import type { EngineTodo } from "@/features/agents/runs/invocations/invocation_types";

const taskStates: Record<NonNullable<EngineTodo["status"]>, TurnTaskState> = {
  pending: "pending",
  active: "working",
  complete: "done",
  blocked: "failed",
  dropped: "skipped",
};

export function EngineTasks({
  todos,
  note,
  live,
}: {
  todos: EngineTodo[];
  note?: string;
  live: boolean;
}) {
  const unfinished = todos.some((todo) => todo.status !== "complete" && todo.status !== "dropped");
  if (!todos.length || (!live && !unfinished)) return null;
  return (
    <TurnTasks
      label="Tasks"
      head={note}
      tasks={todos.map((todo, index) => ({
        id: todo.id ?? `${index}:${todo.content}`,
        title: todo.content,
        state: taskStates[todo.status ?? "pending"],
      }))}
    />
  );
}
