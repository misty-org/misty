import type { SpaceProject, SpaceTask, TaskChange, TaskPriority, TaskStatus } from "./task_types";
import type { TasksAPI } from "./tasks_api";

/** A project's tasks as the text of a JSON file, and that file's name. */
export function tasksFile(
  project: SpaceProject,
  tasks: SpaceTask[],
  labels: { id: string; name: string; tone: number }[],
) {
  const body = {
    project: {
      name: project.name,
      key: project.key,
      description: project.description,
      exportedAt: new Date().toISOString(),
    },
    tasks: tasks.map((task) => ({
      key: task.key,
      title: task.title,
      description: task.description,
      status: task.status,
      priority: task.priority,
      startDate: task.start_on ?? null,
      dueDate: task.due_on ?? null,
      labels: task.label_ids
        .map((id) => labels.find((label) => label.id === id))
        .filter(Boolean)
        .map((label) => ({ name: label?.name, color: label?.tone })),
    })),
  };
  return {
    name: `${project.key.toLowerCase()}-tasks-export.json`,
    text: JSON.stringify(body, null, 2),
  };
}

const statuses: TaskStatus[] = ["backlog", "todo", "in_progress", "in_review", "done", "canceled"];
const priorities: TaskPriority[] = ["none", "low", "medium", "high", "urgent"];

function statusFrom(raw: unknown): TaskStatus {
  const text = String(raw ?? "")
    .toLowerCase()
    .replace(/[\s-]+/g, "_");
  if (statuses.includes(text as TaskStatus)) return text as TaskStatus;
  if (text === "to_do" || text === "planned") return text === "planned" ? "backlog" : "todo";
  if (text === "archived") return "done";
  return "todo";
}

const day = (value: unknown) =>
  typeof value === "string" && /^\d{4}-\d{2}-\d{2}/.test(value) ? value.slice(0, 10) : undefined;

/** The tasks in an exported file. A row without a title is `undefined`. */
export function tasksIn(
  text: string,
  labels: { id: string; name: string }[],
): ((TaskChange & { title: string }) | undefined)[] {
  let parsed: { tasks?: unknown[] };
  try {
    parsed = JSON.parse(text) as { tasks?: unknown[] };
  } catch {
    throw new Error("That file isn't JSON.");
  }
  return (Array.isArray(parsed.tasks) ? parsed.tasks : []).map((raw) => {
    const row = (raw ?? {}) as Record<string, unknown>;
    const title = String(row.title ?? "").trim();
    if (!title) return undefined;
    const priority = String(row.priority ?? "none").replace("no-priority", "none") as TaskPriority;
    const names = Array.isArray(row.labels)
      ? row.labels.map((label) =>
          String((label as { name?: unknown })?.name ?? label).toLowerCase(),
        )
      : [];
    return {
      title: title.slice(0, 240),
      description: typeof row.description === "string" ? row.description : undefined,
      status: statusFrom(row.status),
      priority: priorities.includes(priority) ? priority : "none",
      start_on: day(row.startDate ?? row.start_on),
      due_on: day(row.dueDate ?? row.due_on),
      label_ids: labels
        .filter((label) => names.includes(label.name.toLowerCase()))
        .map((label) => label.id),
    };
  });
}

/** Makes the tasks of an exported file in a project, and says how that went. */
export async function importTasksFile(
  api: Pick<TasksAPI, "createTask">,
  spaceId: string,
  projectId: string,
  text: string,
  labels: { id: string; name: string }[],
) {
  let made = 0;
  let missed = 0;
  for (const row of tasksIn(text, labels)) {
    try {
      if (!row) throw new Error("No title");
      await api.createTask(spaceId, { project_id: projectId, ...row });
      made++;
    } catch {
      missed++;
    }
  }
  return missed ? `${made} tasks imported, ${missed} couldn't be` : `${made} tasks imported`;
}
