import type { SpaceProject, SpaceTask } from "./task_types";

export function taskPrompt(task: SpaceTask, project: SpaceProject | undefined) {
  const where = project ? ` in ${project.name}` : "";
  const description = task.description.trim() ? `\n\n${task.description.trim()}` : "";
  return (
    `Work on ${task.key}: ${task.title}${where}.${description}\n\n` +
    `Read it in full with task_get ${task.key}, and keep it current: ` +
    `set its status with task_update as you go, and comment on the task with what you did.`
  );
}
