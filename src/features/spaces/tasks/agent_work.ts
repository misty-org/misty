import { startTaskThread } from "@/features/agents";
import type { SpaceProject, SpaceTask } from "./task_types";

export function taskInstruction(task: SpaceTask, project: SpaceProject | undefined) {
  const where = project
    ? project.github_repo
      ? ` in ${project.name} (${project.github_repo})`
      : ` in ${project.name}`
    : "";
  const description = task.description.trim() ? `\n\n${task.description.trim()}` : "";
  return (
    `You've been given ${task.key}: ${task.title}${where}.${description}\n\n` +
    `Work on it in this thread. Read it in full with task_get ${task.key}, and keep it current: ` +
    `set its status with task_update as you go, link any pull request you open with task_link_pr ` +
    `and name ${task.key} in it ("Fixes ${task.key}"), and comment on the task with what you did.`
  );
}

export function startAgentOnTask(task: SpaceTask, project: SpaceProject | undefined) {
  if (!task.assignee_agent_id) return Promise.resolve("");
  return startTaskThread({
    agentId: task.assignee_agent_id,
    title: `${task.key} ${task.title}`,
    instruction: taskInstruction(task, project),
    ...(project
      ? { project: { spaceId: project.space_id, projectId: project.id, task: task.key } }
      : {}),
  });
}
