import { importTasksFile, tasksFile } from "@misty/work/tasks/project_transfer";
import type { SpaceProject, SpaceTask } from "@misty/work/tasks/task_types";
import { File, Paths } from "expo-file-system";
import * as Sharing from "expo-sharing";
import { tasksApi, useTasks } from "@/model/task_store";

const labelsOf = (project: SpaceProject) => useTasks.getState().labels.filter((label) => label.space_id === project.space_id);

/** Every task of a project that isn't archived, with the finished ones this phone never read. */
async function everyTask({ id, space_id }: SpaceProject) {
  const found: SpaceTask[] = (await tasksApi.openTasks(space_id)).tasks.filter((task) => task.project_id === id);
  let before: string | undefined;
  do {
    const page = await tasksApi.closedTasks(space_id, id, before);
    found.push(...page.tasks);
    before = page.next;
  } while (before);
  return found;
}

/** Hands a project's tasks to another app as a JSON file. */
export async function exportTasks(project: SpaceProject) {
  const { name, text } = tasksFile(project, await everyTask(project), labelsOf(project));
  const file = new File(Paths.cache, name);
  if (file.exists) file.delete();
  file.create();
  file.writeSync(text);
  await Sharing.shareAsync(file.uri, { mimeType: "application/json" });
  return undefined;
}

/** Makes tasks from a JSON file the person picks, and says how that went. */
export async function importTasks(project: SpaceProject) {
  const picked = await File.pickFileAsync({ mimeTypes: ["application/json"] });
  if (picked.canceled) return undefined;
  const said = await importTasksFile(tasksApi, project.space_id, project.id, await picked.result.text(), labelsOf(project));
  await useTasks.getState().load();
  return said;
}
