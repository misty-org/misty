import { notify } from "@misty/ui";
import { pickFile } from "@/shared/lib/file_pick";
import { tasksAPI } from "./tasks_api";
import {
  type SpaceProject,
  type SpaceTask,
  type TaskPriority,
  type TaskStatus,
} from "./task_types";

export function exportTasks(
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
  const url = URL.createObjectURL(
    new Blob([JSON.stringify(body, null, 2)], { type: "application/json" }),
  );
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = `${project.key.toLowerCase()}-tasks-export.json`;
  anchor.click();
  window.setTimeout(() => URL.revokeObjectURL(url), 30_000);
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

export async function importTasks(
  spaceId: string,
  project: SpaceProject,
  labels: { id: string; name: string }[],
) {
  const file = await pickFile({ accept: ".json" });
  if (!file) return;
  let parsed: { tasks?: unknown[] };
  try {
    parsed = JSON.parse(await file.text()) as { tasks?: unknown[] };
  } catch {
    notify({ message: "That file isn't JSON.", tone: "error" });
    return;
  }
  const rows = Array.isArray(parsed.tasks) ? parsed.tasks : [];
  let made = 0;
  let missed = 0;
  for (const raw of rows) {
    const row = (raw ?? {}) as Record<string, unknown>;
    const title = String(row.title ?? "").trim();
    if (!title) {
      missed++;
      continue;
    }
    const priority = String(row.priority ?? "none").replace("no-priority", "none") as TaskPriority;
    const day = (value: unknown) =>
      typeof value === "string" && /^\d{4}-\d{2}-\d{2}/.test(value)
        ? value.slice(0, 10)
        : undefined;
    const names = Array.isArray(row.labels)
      ? row.labels.map((label) =>
          String((label as { name?: unknown })?.name ?? label).toLowerCase(),
        )
      : [];
    try {
      await tasksAPI.createTask(spaceId, {
        project_id: project.id,
        title: title.slice(0, 240),
        description: typeof row.description === "string" ? row.description : undefined,
        status: statusFrom(row.status),
        priority: priorities.includes(priority) ? priority : "none",
        start_on: day(row.startDate ?? row.start_on),
        due_on: day(row.dueDate ?? row.due_on),
        label_ids: labels
          .filter((label) => names.includes(label.name.toLowerCase()))
          .map((label) => label.id),
      });
      made++;
    } catch {
      missed++;
    }
  }
  notify({
    message: missed ? `${made} tasks imported, ${missed} couldn't be` : `${made} tasks imported`,
  });
}
