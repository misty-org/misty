import type { EngineTodo } from "../runs/invocation_types";

const states = {
  pending: "pending",
  active: "working",
  complete: "done",
  blocked: "failed",
  dropped: "skipped",
} as const;

/** An agent's own list, as the rows every app draws. Nothing is under way once its turn is over. */
export const todoTasks = (todos: readonly EngineTodo[], live: boolean) =>
  todos.map((todo, index) => ({
    id: todo.id ?? `${index}:${todo.content}`,
    title: todo.content,
    state: states[todo.status === "active" && !live ? "pending" : (todo.status ?? "pending")],
  }));

/** A list that was finished says nothing once its turn is over. */
export const showsTodos = (todos: readonly EngineTodo[], live: boolean) =>
  todos.length > 0 &&
  (live || todos.some((todo) => todo.status !== "complete" && todo.status !== "dropped"));
