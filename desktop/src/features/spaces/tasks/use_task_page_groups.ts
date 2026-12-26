import { useEffect } from "react";
import type { ScheduledTask } from "@misty/ui";
import { assigneeName } from "./TaskFace";
import { viewListsFinished, type TaskGrouping } from "@misty/work/tasks/task_display";
import {
  columnGroups,
  statusGroup,
  taskGroups,
  valueGroups,
  type GroupingFrom,
  type TaskGroup,
} from "@misty/work/tasks/task_groups";
import { spanWords, taskSpan } from "@misty/work/tasks/task_moves";
import { filterCount } from "@misty/work/tasks/task_view";
import type { SpaceTask } from "@misty/work/tasks/task_types";
import type { TasksPageState } from "./use_tasks_page_state";

export interface ShownGroup extends TaskGroup {
  /** What it is folded under. */
  foldKey: string;
  count?: number;
  /** Not read yet, so what is in it isn't known. */
  unread: boolean;
  /** There are older ones to read. */
  more: boolean;
}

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
  const groups = (layout === "board" ? boardGroups() : listGroups()).map(shownAs);
  const isFolded = (group: ShownGroup) =>
    layout !== "board" && groupBy !== "none" && display.folded.includes(group.foldKey);
  const ordered: SpaceTask[] = groups.flatMap((group) => (isFolded(group) ? [] : group.tasks));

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

  return { groupBy, groups, isFolded, ordered, scheduled, narrowed };
}

export type TaskPageGroups = ReturnType<typeof useTaskPageGroups>;
