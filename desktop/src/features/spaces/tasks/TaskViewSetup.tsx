import type { WorkbenchItem } from "@misty/ui";
import { workDraftPort } from "@/shared/lib/work_draft_port";
import type { SpaceTask } from "@misty/work/tasks/task_types";
import { TaskMenuItems } from "./TaskMenus";
import type { TaskViewProps } from "./TaskPanel";
import type { TaskPageActions } from "./use_task_page_actions";
import type { TasksPageState } from "./use_tasks_page_state";

/** The Work workspace of a task: one it has, or what starts one. */
export type WorkspaceFor = (task: {
  id: string;
  teamId: string;
  key: string;
  title: string;
  projectId?: string;
  spaceId?: string;
}) => WorkbenchItem["workspace"];

/** What an open task and every task's menu are given, wherever on the page they stand. */
export function taskViews(s: TasksPageState, a: TaskPageActions, workspaceFor?: WorkspaceFor) {
  const { data, people, teams, work } = s;
  const canRun = Boolean(workDraftPort.maybe());
  const shared = (task: SpaceTask) => ({
    people: people.of(task.space_id),
    labels: data.labels.filter((label) => label.space_id === task.space_id),
    projects: work.projects,
    cycles: work.cycles,
    followed: work.subscriptions.includes(task.id),
    onFollow: (on: boolean) => void work.follow(task.id, on),
  });
  const workspaceOf = (task: SpaceTask) =>
    workspaceFor?.({
      id: task.id,
      teamId: task.team_id,
      key: task.key,
      title: task.title,
      ...(task.project_id ? { projectId: task.project_id, spaceId: task.space_id } : {}),
    });
  const menu = (task: SpaceTask) => (
    <TaskMenuItems
      task={task}
      {...shared(task)}
      setup={a.chips.setupOf(task)}
      teams={teams}
      onChange={(next) => a.quietChange(task, next)}
      onCopy={a.copy}
      onArchive={() => void a.archive([task], !task.archived_at)}
      onDelete={() => a.remove([task])}
      onDuplicate={() => a.duplicate(task)}
      onRemind={(until, words) => a.remind([task], until, words)}
      starred={work.isFavorite("task", task.id)}
      onStar={() => work.toggleFavorite("task", task.id)}
      onMove={(teamId) => void a.moveTo([task], teamId)}
      onRun={canRun ? () => s.setWorking(task) : undefined}
      onPlan={() => a.plan(task)}
      workspace={workspaceOf(task)}
    />
  );
  const viewProps = (task: SpaceTask): Omit<TaskViewProps, "onClose"> => ({
    ...shared(task),
    spaceId: task.space_id,
    task,
    teams,
    setups: data.setups,
    me: s.me,
    candidates: s.allKnown.filter((item) => item.space_id === task.space_id && !item.archived_at),
    onDuplicateOf: a.markDuplicate,
    onRemind: (item, until, words) => a.remind([item], until, words),
    onUpdate: a.change,
    onStep: a.step,
    onOpenTask: a.openById,
    onCreateSubtask: a.createSubtask,
    onMove: (moved, teamId) => void a.moveTo([moved], teamId),
    onDelete: (gone) => a.remove([gone]),
    onCopy: a.copy,
    linkOf: a.taskLink,
    taskKeys: () =>
      new Map(
        s.allKnown.map((item) => [item.key, { id: item.id, key: item.key, title: item.title }]),
      ),
    onLabelMade: data.reloadLabels,
    menu,
  });
  return { canRun, workspaceOf, menu, viewProps };
}
