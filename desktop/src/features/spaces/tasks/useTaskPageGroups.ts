import { useEffect } from "react";
import type { ScheduledTask } from "@misty-ui/desktop";
import { assigneeName } from "./TaskFace";
import { viewListsFinished, type TaskGrouping } from "@misty/work/tasks/taskDisplay";
import {
  columnGroups,
  crossing,
  statusGroup,
  subGroups,
  taskGroups,
  valueGroups,
  type GroupingFrom,
  type TaskGroup,
} from "@misty/work/tasks/taskGroups";
import { spanWords, taskSpan } from "@misty/work/tasks/taskMoves";
import { filterCount } from "@misty/work/tasks/taskView";
import type { SpaceTask } from "@misty/work/tasks/taskTypes";
import type { TasksPageState } from "./useTasksPageState";

export interface ShownGroup extends TaskGroup {
  /** What it is folded under. */
  foldKey: string;
  count?: number;
  /** Not read yet, so what is in it isn't known. */
  unread: boolean;
  /** There are older ones to read. */
  more: boolean;
  /** The groups it is where they cross, when lists are grouped twice. */
  parts?: readonly TaskGroup[];
  /** What it is cut into, in order. A board keeps those that hold nothing, so its lanes line up. */
  subs?: ShownGroup[];
}

/** What a group is of, or the first of the groups that it is where they cross. */
export const groupSays = <Fact extends "kind" | "teamId">(group: ShownGroup, fact: Fact) =>
  (group.parts ?? [group]).find((part) => part[fact] !== undefined)?.[fact];

/** How the open list can be grouped: a cycle needs a team that plans in them, a milestone a project. */
export const groupingFits = (groupBy: TaskGrouping, s: TasksPageState) =>
  groupBy === "team"
    ? !s.team
    : groupBy === "project"
      ? !s.list.project
      : groupBy === "milestone"
        ? Boolean(s.list.project?.milestones.length)
        : groupBy === "cycle"
          ? !s.list.cycle && Boolean(s.placeCycles.length)
          : true;
const groupingHere = (groupBy: TaskGrouping, s: TasksPageState) =>
  groupingFits(groupBy, s) ? groupBy : "status";

export function useTaskPageGroups(s: TasksPageState) {
  const { data, people, teams, team, setup, view, layout, display, filter, scope } = s;
  const { openTasks, closedTasks, archivedTasks, closed, sources, allKnown } = s;
  const narrowed = Boolean(filterCount(filter) || filter.query.trim());
  const listsFinished = viewListsFinished(view.id);
  const from: GroupingFrom = {
    teams: team ? [team] : teams,
    labels: data.labels,
    projects: s.placeProjects,
    cycles: team ? s.placeCycles : s.work.cycles,
    members: people.everyone.members,
    me: s.me,
    setup,
  };
  // The backlog has no columns of its own, and a board of one column says nothing.
  const asked = groupingHere(display.groupBy, s);
  const groupBy: TaskGrouping =
    layout !== "board"
      ? asked
      : asked === "none"
        ? "status"
        : view.id === "backlog" && asked === "status"
          ? "priority"
          : asked;

  const finishedShown = display.showFinished && listsFinished ? (closedTasks ?? []) : [];
  const shownAs = (group: TaskGroup): ShownGroup => {
    const finished = group.read === "finished" || group.kind === "done";
    const unread = group.read === "archived" ? !archivedTasks : finished && !closed;
    const onlyDone =
      group.kind === "done" &&
      setup?.columns.filter((column) => column.kind === "done").length === 1;
    return {
      ...group,
      foldKey: group.kind === "done" ? "closed" : group.key,
      unread,
      more: finished && Boolean(closed?.more),
      count: unread
        ? undefined
        : onlyDone && team && !narrowed && scope.kind === "team"
          ? Math.max(team.done_count, group.tasks.length)
          : group.tasks.length,
    };
  };

  const listGroups = (): TaskGroup[] => {
    if (groupBy !== "status")
      return valueGroups([...openTasks, ...finishedShown], groupBy, from).filter(
        (group) => group.tasks.length || display.showEmpty || groupBy === "none",
      );
    return taskGroups(
      [...openTasks, ...(closedTasks ?? []), ...(archivedTasks ?? [])],
      "status",
      from,
    ).filter((group) => {
      if (view.id === "backlog") return group.key === "backlog";
      if (view.id === "active" && group.key === "backlog") return false;
      if (group.read) return listsFinished && (shownAs(group).unread || group.tasks.length > 0);
      return group.tasks.length > 0 || display.showEmpty;
    });
  };
  const boardGroups = (): TaskGroup[] => {
    if (groupBy !== "status")
      return valueGroups([...openTasks, ...finishedShown], groupBy, from).filter(
        // An empty column is still a place to drop a task, where one can be put there that way.
        (group) => group.tasks.length || display.showEmpty || group.change || group.teamId,
      );
    return [
      ...(view.id === "active" ? [] : [statusGroup(openTasks, "backlog")]),
      ...columnGroups([...openTasks, ...(closedTasks ?? [])], setup),
    ];
  };
  const whole = (layout === "board" ? boardGroups() : listGroups()).map(shownAs);
  const subGroupBy: TaskGrouping =
    groupBy === "none" || groupBy === display.subGroupBy || !groupingFits(display.subGroupBy, s)
      ? "none"
      : display.subGroupBy;
  const cuts = subGroups(
    whole.flatMap((group) => group.tasks),
    subGroupBy,
    from,
  );
  /** The rows across a board that is grouped twice. */
  const lanes: ShownGroup[] =
    layout === "board"
      ? cuts.map((cut) => ({
          ...cut,
          foldKey: `lane:${cut.key}`,
          count: cut.tasks.length,
          unread: false,
          more: false,
        }))
      : [];
  const groups: ShownGroup[] = !cuts.length
    ? whole
    : whole.map((group) => {
        const subs = cuts
          .map((cut): ShownGroup => {
            const sub = crossing(group, cut);
            return {
              ...sub,
              foldKey: sub.key,
              count: sub.tasks.length,
              unread: false,
              more: false,
              parts: [group, cut],
            };
          })
          .filter((sub) => layout === "board" || sub.tasks.length);
        return { ...group, subs, tasks: subs.flatMap((sub) => sub.tasks) };
      });
  const isFolded = (group: ShownGroup) =>
    (layout !== "board" || group.foldKey.startsWith("lane:")) &&
    groupBy !== "none" &&
    display.folded.includes(group.foldKey);
  const ordered: SpaceTask[] = groups.flatMap((group) => {
    if (isFolded(group)) return [];
    if (!group.subs) return group.tasks;
    return group.subs.flatMap((sub, at) => (isFolded(lanes[at] ?? sub) ? [] : sub.tasks));
  });

  const scheduled: ScheduledTask[] =
    layout !== "timeline"
      ? []
      : [...openTasks, ...(listsFinished ? (closedTasks ?? []) : [])].flatMap((task) => {
          const span = taskSpan(task);
          if (!span) return [];
          const kids = allKnown.filter((child) => child.parent_task_id === task.id);
          return [
            {
              id: task.id,
              taskKey: task.key,
              title: task.title,
              status: task.status,
              start: span.from,
              end: span.to,
              children: display.includeSubtasks
                ? undefined
                : kids.map((child) => `${child.key} ${child.title}`),
              detail: [spanWords(span), assigneeName(task, people.everyone)]
                .filter(Boolean)
                .join(", "),
            },
          ];
        });

  const { loadClosed, loadArchived } = data;
  const unfolded = (read: "finished" | "archived") =>
    layout === "list" && groups.some((group) => group.read === read && !isFolded(group));
  // With no open work left, whether there is anything at all is in what is finished.
  const bare =
    layout === "list" &&
    groupBy === "status" &&
    listsFinished &&
    data.tasksReady &&
    !openTasks.length;
  const needsClosed =
    !closed &&
    ((listsFinished && (layout === "timeline" || display.showFinished)) ||
      (layout === "board" && groupBy === "status") ||
      bare ||
      unfolded("finished"));
  const needsArchived = !archivedTasks && (bare || unfolded("archived"));
  useEffect(() => {
    if (needsClosed) void loadClosed(sources).catch(() => undefined);
    // Reading once is enough. What changes later is placed as it is told.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [needsClosed, sources]);
  useEffect(() => {
    if (needsArchived) void loadArchived(sources).catch(() => undefined);
  }, [needsArchived, sources, loadArchived]);

  return { groupBy, subGroupBy, groups, lanes, isFolded, ordered, scheduled, narrowed };
}

export type TaskPageGroups = ReturnType<typeof useTaskPageGroups>;
