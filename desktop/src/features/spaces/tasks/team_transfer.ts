import { notify } from "@misty/ui";
import { importTasksFile, tasksFile } from "@misty/work/tasks/team_transfer";
import type { SpaceTeam, SpaceTask, TaskLabel } from "@misty/work/tasks/task_types";
import { pickFile } from "@/shared/lib/file_pick";
import { tasksAPI } from "./tasks_api";
import { failed } from "./task_errors";

export function exportTasks(team: SpaceTeam, tasks: SpaceTask[], labels: TaskLabel[]) {
  const { name, text } = tasksFile(team, tasks, labels);
  const url = URL.createObjectURL(new Blob([text], { type: "application/json" }));
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = name;
  anchor.click();
  window.setTimeout(() => URL.revokeObjectURL(url), 30_000);
}

export async function importTasks(spaceId: string, team: SpaceTeam, labels: TaskLabel[]) {
  const file = await pickFile({ accept: ".json" });
  if (!file) return;
  try {
    const message = await importTasksFile(tasksAPI, spaceId, team.id, await file.text(), labels);
    notify({ message });
  } catch (error) {
    failed("The tasks couldn't be imported.")(error);
  }
}
