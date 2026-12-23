import { notify } from "@misty/ui";
import { importTasksFile, tasksFile } from "@misty/work/tasks/project_transfer";
import type { SpaceProject, SpaceTask, TaskLabel } from "@misty/work/tasks/task_types";
import { pickFile } from "@/shared/lib/file_pick";
import { tasksAPI } from "./tasks_api";
import { failed } from "./task_errors";

export function exportTasks(project: SpaceProject, tasks: SpaceTask[], labels: TaskLabel[]) {
  const { name, text } = tasksFile(project, tasks, labels);
  const url = URL.createObjectURL(new Blob([text], { type: "application/json" }));
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = name;
  anchor.click();
  window.setTimeout(() => URL.revokeObjectURL(url), 30_000);
}

export async function importTasks(spaceId: string, project: SpaceProject, labels: TaskLabel[]) {
  const file = await pickFile({ accept: ".json" });
  if (!file) return;
  try {
    const message = await importTasksFile(tasksAPI, spaceId, project.id, await file.text(), labels);
    notify({ message });
  } catch (error) {
    failed("The tasks couldn't be imported.")(error);
  }
}
