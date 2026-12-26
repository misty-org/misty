import type { SpaceTeam, SpaceTask } from "./task_types";

export function taskPrompt(task: SpaceTask, team: SpaceTeam | undefined) {
  const where = team ? ` in ${team.name}` : "";
  const description = task.description.trim() ? `\n\n${task.description.trim()}` : "";
  return (
    `Work on ${task.key}: ${task.title}${where}.${description}\n\n` +
    `Read it in full with task_get ${task.key}, and keep it current: ` +
    `set its status with task_update as you go, and comment on the task with what you did.`
  );
}
