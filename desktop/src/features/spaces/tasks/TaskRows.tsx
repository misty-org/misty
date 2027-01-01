import type { ReactNode } from "react";
import { taskFacts, taskMoments, taskPlaces } from "./TaskFacts";
import { NewTaskRow } from "./NewTaskRow";
import { TeamMark } from "./ToneIcon";
import { groupSays, type ShownGroup, type TaskPageGroups } from "./useTaskPageGroups";
import type { Press, TaskPageActions } from "./useTaskPageActions";
import type { TasksPageState } from "./useTasksPageState";
import type { TaskShown } from "@misty/core/tasks/taskDisplay";
import type { SpaceTask } from "@misty/core/tasks/taskTypes";

export interface TaskViewProps {
  s: TasksPageState;
  g: TaskPageGroups;
  a: TaskPageActions;
  menu(task: SpaceTask): ReactNode;
}

export const plainPress: Press = { metaKey: false, ctrlKey: false, shiftKey: false };

/** What a task shows and offers, the same in a list and on a board. */
export function rowOf({ s, a }: Pick<TaskViewProps, "s" | "a">, task: SpaceTask) {
  return {
    ...taskFacts(task, s.people.everyone, s.data.labels, {
      hidden: s.display.hidden,
      hiddenFields: s.display.hiddenFields,
      fields: a.fieldsOf(task),
      chips: a.chips,
      checked: s.picked.includes(task.id),
      subtasksOf: (parent) => s.allKnown.filter((item) => item.parent_task_id === parent.id),
      onOpenTask: (taskId) => a.openById(taskId),
      skipEmptyPriority: s.layout === "board",
    }),
    status: task.status,
    moments: taskMoments(task, s.display.added),
    onOpen: (event?: Press) => a.press(task, event ?? plainPress),
  };
}

/** What a task belongs to, where the list or its groups don't say so already. */
export function placesOf({ s, g, a }: Pick<TaskViewProps, "s" | "g" | "a">, task: SpaceTask) {
  const { list, display } = s;
  const said: Partial<Record<TaskShown, unknown>> = {
    team: s.team,
    project: list.project,
    cycle: list.cycle,
  };
  const leaves = (fact: TaskShown) =>
    Boolean(said[fact]) ||
    g.groupBy === fact ||
    g.subGroupBy === fact ||
    display.hidden.includes(fact);
  const team = leaves("team") ? undefined : s.teams.find((item) => item.id === task.team_id);
  return {
    places: [
      ...(team
        ? [{ name: team.name, mark: <TeamMark setups={s.data.setups} teamId={team.id} /> }]
        : []),
      ...taskPlaces(task, a.chips, leaves),
    ],
  };
}

/** The row to type a new task in, while one is being added to the group. */
export function GroupNewTask({
  s,
  a,
  group,
}: Pick<TaskViewProps, "s" | "a"> & { group: ShownGroup }) {
  const preset = s.addingTo === group.key ? a.presetOf(group) : undefined;
  if (!preset) return null;
  const groupTeam = groupSays(group, "teamId");
  const teamOf = (id: string) => s.teams.find((team) => team.id === id);
  return (
    <NewTaskRow
      status={groupSays(group, "kind") ?? s.seedIn(s.defaultTeam?.space_id ?? "").status ?? "todo"}
      teamId={groupTeam ?? s.defaultTeam?.id ?? ""}
      teams={
        s.list.project
          ? s.teams.filter((team) => s.list.project?.team_ids.includes(team.id))
          : s.teams
      }
      setups={s.data.setups}
      spaces={s.spaces}
      fixed={Boolean(s.team ?? groupTeam)}
      onAdd={(title, teamId) => a.add(title, a.presetOf(group, teamOf(teamId)) ?? {}, teamId)}
      onDone={() => s.setAddingTo(null)}
    />
  );
}
