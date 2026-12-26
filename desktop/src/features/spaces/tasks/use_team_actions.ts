import { notify } from "@misty/ui";
import type { SpaceTeam } from "@misty/work/tasks/task_types";
import { failed } from "./task_errors";
import { tasksAPI } from "./tasks_api";
import type { TasksPageState } from "./use_tasks_page_state";

/** What a person can do with a team they are in, or could be. */
export function teamActions({ data, me, go, place }: TasksPageState) {
  const join = (team: SpaceTeam) =>
    void tasksAPI.addTeamMember(place, team.id, me).then(() => {
      data.reloadTeams();
      notify({ message: `You joined ${team.name}` });
    }, failed("You couldn't join that team."));
  const leave = (team: SpaceTeam) =>
    void tasksAPI.removeTeamMember(place, team.id, me).then(() => {
      data.reloadTeams();
      if (team.private) go({ kind: "mine" });
      notify({
        message: `You left ${team.name}`,
        // Nobody can walk back into a private team.
        ...(team.private ? {} : { action: { label: "Undo", onSelect: () => join(team) } }),
      });
    }, failed("You couldn't leave that team."));
  const archive = (team: SpaceTeam, archived = true) =>
    void tasksAPI.updateTeam(place, team.id, { archived }).then(() => {
      data.reloadTeams();
      notify({
        message: `${archived ? "Archived" : "Restored"} ${team.name}`,
        ...(archived ? { action: { label: "Undo", onSelect: () => archive(team, false) } } : {}),
      });
    }, failed("The team couldn't be changed."));
  return { join, leave, archive };
}
