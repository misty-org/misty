import {
  TagDot,
  TaskStatusMark,
  type MenuIcon,
  type SearchablePickerOption,
} from "@misty-ui/desktop";
import { laterChoices } from "@misty/work/tasks/inboxWords";
import { statusChoiceChange, statusChoiceValue } from "@misty/work/tasks/taskColumns";
import { labelChoices } from "@misty/work/tasks/taskLabels";
import type { SpaceTask, TaskChange, TaskPriority } from "@misty/work/tasks/taskTypes";
import { assigneeChange, assigneeValue } from "./TaskMenus";
import {
  assigneeOptions,
  priorityOptions,
  statusChoiceOptions,
  statusOptions,
} from "./TaskProperties";
import { teamOptions } from "./TeamOptions";
import type { TaskPageActions } from "./useTaskPageActions";
import type { CommandPage, TasksPageState } from "./useTasksPageState";
import { cycleOptions, estimateOptions, milestoneOptions, projectOptions } from "./WorkOptions";

export interface CommandChoice {
  id: string;
  label: string;
  icon?: MenuIcon;
  keywords?: string[];
  checked?: boolean;
  /** The menu stays open for another one. */
  stays?: boolean;
  onPick(): void;
}

const same = <Value,>(values: Value[]) =>
  values.every((value) => value === values[0]) ? values[0] : undefined;

/** What can be picked in each list of the task menu, for the tasks it is about. */
export function commandChoices({
  page,
  tasks,
  s,
  a,
}: {
  page: CommandPage;
  tasks: SpaceTask[];
  s: TasksPageState;
  a: TaskPageActions;
}): CommandChoice[] {
  const [first] = tasks;
  if (!first) return [];
  const { setupOf, projects, cycles } = a.chips;
  const change = (changeOf: (task: SpaceTask) => TaskChange | undefined) =>
    a.changeTargets(tasks, changeOf);
  const teamId = same(tasks.map((task) => task.team_id));
  const from = (
    options: readonly SearchablePickerOption[],
    picked: (task: SpaceTask) => string | undefined,
    changeOf: (value: string, task: SpaceTask) => TaskChange,
  ): CommandChoice[] =>
    options.map(({ value, id, label, icon }) => ({
      id: id ?? value,
      label,
      icon,
      checked: tasks.every((task) => (picked(task) ?? "") === value),
      onPick: () => change((task) => changeOf(value, task)),
    }));
  switch (page) {
    case "status":
      // Several teams can have different columns, and then only the kinds are the same.
      return teamId
        ? from(
            statusChoiceOptions(setupOf(first)),
            (task) => statusChoiceValue(task, setupOf(task)),
            statusChoiceChange,
          )
        : from(
            statusOptions(),
            (task) => task.status,
            (status) => ({ status: status as SpaceTask["status"] }),
          );
    case "priority": {
      // What waits for a priority goes on with the one that is picked.
      const { held } = s;
      return from(
        priorityOptions().filter(({ value }) => !held.length || value !== "none"),
        (task) => task.priority,
        (priority, task) => ({
          ...held.find((item) => item.id === task.id)?.change,
          priority: priority as TaskPriority,
        }),
      );
    }
    case "assignee":
      return from(assigneeOptions(s.people.of(s.place)), assigneeValue, assigneeChange).map(
        (choice) => ({ ...choice, id: choice.id || "no-one" }),
      );
    case "project":
      return from(
        projectOptions(projects, teamId, first.project_id),
        (task) => task.project_id,
        (project_id) => ({ project_id }),
      );
    case "milestone": {
      const projectId = same(tasks.map((task) => task.project_id));
      const project = projects.find((item) => item.id === projectId);
      return from(
        milestoneOptions(project),
        (task) => task.milestone_id,
        (milestone_id) => ({ milestone_id }),
      );
    }
    case "cycle":
      return teamId
        ? from(
            cycleOptions(cycles, teamId, first.cycle_id),
            (task) => task.cycle_id,
            (cycle_id) => ({ cycle_id }),
          )
        : [];
    case "estimate":
      return from(
        estimateOptions(setupOf(first)?.estimates ?? ""),
        (task) => (task.estimate ? String(task.estimate) : ""),
        (value) => ({ estimate: value ? Number(value) : null }),
      );
    case "labels":
      return labelChoices(s.data.labels).map((choice) => {
        const has = (task: SpaceTask) => choice.ids.some((id) => task.label_ids.includes(id));
        const all = tasks.every(has);
        return {
          id: choice.value,
          label: choice.name,
          icon: <TagDot color={choice.tone} label={choice.name} />,
          checked: all,
          stays: true,
          onPick: () =>
            change((task) => {
              if (all)
                return { label_ids: task.label_ids.filter((id) => !choice.ids.includes(id)) };
              return has(task) ? undefined : { label_ids: [...task.label_ids, choice.ids[0]!] };
            }),
        };
      });
    case "team":
      return teamOptions(s.teams, s.data.setups, s.spaces).map(({ value, label, icon }) => ({
        id: value,
        label,
        icon,
        checked: teamId === value,
        onPick: () => void a.moveTo(tasks, value),
      }));
    case "remind":
      return laterChoices().map(({ label, at, words }) => ({
        id: label,
        label,
        onPick: () => {
          // What waits to be looked at is put away until then. The rest only comes to mind again.
          a.remind(tasks, at, words);
        },
      }));
    case "duplicate":
    case "blocked_by":
    case "blocks":
    case "related":
      return s.allKnown
        .filter((task) => !tasks.includes(task) && !task.archived_at)
        .map((task) => ({
          id: task.id,
          label: `${task.key} ${task.title}`,
          icon: <TaskStatusMark status={task.status} bare />,
          onPick: () => tasks.forEach((item) => a.relate(item, task, page)),
        }));
    default:
      return [];
  }
}
