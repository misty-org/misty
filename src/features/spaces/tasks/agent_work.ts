import { startTaskThreadPort } from "@/features/spaces/overview/section_ports";
import type { SpaceProject, SpaceTask } from "./task_types";

export function taskInstruction(task: SpaceTask, project: SpaceProject | undefined) {
  const where = project ? ` in ${project.name}` : "";
  const description = task.description.trim() ? `\n\n${task.description.trim()}` : "";
  return (
    `You've been given ${task.key}: ${task.title}${where}.${description}\n\n` +
    `Work on it in this thread. Read it in full with task_get ${task.key}, and keep it current: ` +
    `set its status with task_update as you go, and comment on the task with what you did.`
  );
}

export function startAgentOnTask(task: SpaceTask, project: SpaceProject | undefined) {
  if (!task.assignee_agent_id) return Promise.resolve("");
  const start = startTaskThreadPort.maybe();
  if (!start) return Promise.resolve("");
  return start({
    agentId: task.assignee_agent_id,
    title: `${task.key} ${task.title}`,
    instruction: taskInstruction(task, project),
  });
}
