import { importTasksFile, tasksFile } from "@misty/work/tasks/team_transfer";
import type { SpaceTeam, SpaceTask } from "@misty/work/tasks/task_types";
import { File, Paths } from "expo-file-system";
import * as Sharing from "expo-sharing";
import { tasksApi, useTasks } from "@/model/task_store";

const labelsOf = (team: SpaceTeam) => useTasks.getState().labels.filter((label) => label.space_id === team.space_id);

/** Every task of a team that isn't archived, with the finished ones this phone never read. */
async function everyTask({ id, space_id }: SpaceTeam) {
  const found: SpaceTask[] = (await tasksApi.openTasks(space_id)).tasks.filter((task) => task.team_id === id);
  let before: string | undefined;
  do {
    const page = await tasksApi.closedTasks(space_id, { team: id }, before);
    found.push(...page.tasks);
    before = page.next;
  } while (before);
  return found;
}

/** Hands a team's tasks to another app as a JSON file. */
export async function exportTasks(team: SpaceTeam) {
  const { name, text } = tasksFile(team, await everyTask(team), labelsOf(team));
  const file = new File(Paths.cache, name);
  if (file.exists) file.delete();
  file.create();
  file.writeSync(text);
  await Sharing.shareAsync(file.uri, { mimeType: "application/json" });
  return undefined;
}

/** Makes tasks from a JSON file the person picks, and says how that went. */
export async function importTasks(team: SpaceTeam) {
  const picked = await File.pickFileAsync({ mimeTypes: ["application/json"] });
  if (picked.canceled) return undefined;
  const said = await importTasksFile(tasksApi, team.space_id, team.id, await picked.result.text(), labelsOf(team));
  await useTasks.getState().load();
  return said;
}
