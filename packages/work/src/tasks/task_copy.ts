import type { SpaceTask } from "./task_types";

export const taskLink = (task: Pick<SpaceTask, "id" | "space_id">) =>
  `misty://open/spaces/${encodeURIComponent(task.space_id)}/tasks?task=${encodeURIComponent(task.id)}`;

export const projectLink = (project: { id: string; space_id: string }) =>
  `misty://open/spaces/${encodeURIComponent(project.space_id)}/tasks?project=${encodeURIComponent(project.id)}`;

/** What a link to a task leads to, or nothing when it is a link to something else. */
export function readTaskLink(url: string) {
  const found = /^misty(?:-dev)?:\/\/open\/spaces\/([^/?#]+)\/tasks\?(?:[^#]*&)?task=([^&#]+)/.exec(
    url.trim(),
  );
  if (!found) return undefined;
  try {
    return { spaceId: decodeURIComponent(found[1]!), taskId: decodeURIComponent(found[2]!) };
  } catch {
    return undefined;
  }
}

export function taskMarkdown(task: Pick<SpaceTask, "key" | "title" | "description">) {
  const body = task.description.trim();
  return body ? `# ${task.key} ${task.title}\n\n${body}` : `# ${task.key} ${task.title}`;
}

/** A name for the branch a task is worked on in, such as web-12-fix-the-header. */
export function taskBranch(task: Pick<SpaceTask, "key" | "title">) {
  const words = task.title
    .normalize("NFKD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, "-")
    .slice(0, 48)
    .replace(/^-+|-+$/g, "");
  return [task.key.toLowerCase(), words].filter(Boolean).join("-");
}

/** A list of tasks as a checklist under its headings. */
export const taskListMarkdown = (
  title: string,
  groups: readonly { title: string; tasks: readonly SpaceTask[] }[],
) =>
  [
    `# ${title}`,
    ...groups
      .filter((group) => group.tasks.length)
      .map((group) =>
        [`## ${group.title}`, group.tasks.map((task) => taskLine(task)).join("\n")].join("\n\n"),
      ),
  ].join("\n\n");

const taskLine = (task: SpaceTask) =>
  `- [${task.status === "done" ? "x" : " "}] ${task.key} ${task.title}`;
