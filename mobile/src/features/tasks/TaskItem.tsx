import { cycleName } from "@misty/core/tasks/cycles";
import { estimateName } from "@misty/core/tasks/estimates";
import { dueState, dueWords } from "@misty/core/tasks/taskDates";
import type { TaskShown } from "@misty/core/tasks/taskDisplay";
import { fieldWords, orderedFields } from "@misty/core/tasks/taskFields";
import { recurrenceWords } from "@misty/core/tasks/recurrence";
import { taskIsOpen, type SpaceTask } from "@misty/core/tasks/taskTypes";
import { checklistOf } from "@misty/core/tasks/taskView";
import {
  TaskCard,
  TaskRow,
  type RowActions,
  type TaskFactsShown,
  type TaskRowProps,
} from "@misty-ui/mobile";
import { useChats } from "@/state/chatStore";
import { useProject, useSetup, useTasks } from "@/state/taskStore";
import { TaskFace } from "./TaskFace";

/** A task's labels as the marks beside it. */
export const useTagsOf = (labelIds: readonly string[]) => {
  const labels = useTasks((state) => state.labels);
  return labels
    .filter((label) => labelIds.includes(label.id))
    .map(({ name, tone }) => ({ name, color: tone }));
};

/** What a view leaves out of each task. */
export type LeftOut = {
  hidden?: readonly TaskShown[];
  hiddenFields?: readonly string[];
  /** The list is only the person's own, so whose it is goes without saying. */
  mine?: boolean;
};

/** What a row or a card says of a task, less what the view leaves out. */
function useFacts(
  task: SpaceTask,
  { hidden = [], hiddenFields = [], mine }: LeftOut,
): TaskFactsShown {
  const labels = useTagsOf(task.label_ids);
  const setup = useSetup(task.team_id);
  const project = useProject(task.project_id);
  const cycle = useTasks((state) => state.cycles.find((item) => item.id === task.cycle_id));
  const planned: { fact: TaskShown; name: string; value?: string }[] = [
    { fact: "project", name: "Project", value: project?.name },
    {
      fact: "milestone",
      name: "Milestone",
      value: project?.milestones.find((item) => item.id === task.milestone_id)?.name,
    },
    { fact: "cycle", name: "Cycle", value: cycle && cycleName(cycle) },
    {
      fact: "estimate",
      name: "Estimate",
      value:
        task.estimate === undefined ? undefined : estimateName(task.estimate, setup?.estimates),
    },
  ];
  const assignee = useChats((state) =>
    state.people.find((person) => person.id === task.assignee_user_id),
  );
  const closed = !taskIsOpen(task);
  const who = mine || hidden.includes("assignee") ? undefined : assignee;
  return {
    taskKey: task.key,
    hideKey: hidden.includes("key"),
    title: task.title,
    status: task.status,
    priority: task.priority,
    labels: hidden.includes("labels") ? [] : labels,
    subtasks: task.subtask_count
      ? { done: task.subtasks_done, total: task.subtask_count }
      : undefined,
    checklist: hidden.includes("checklist") ? undefined : checklistOf(task.description),
    due: task.due_on && !hidden.includes("due") ? dueWords(task.due_on, closed) : undefined,
    dueTone: dueState(task.due_on, closed),
    repeats: task.recurrence ? recurrenceWords(task.recurrence) : undefined,
    fields: [
      ...planned.flatMap(({ fact, name, value }) =>
        value && !hidden.includes(fact) ? [{ name, value }] : [],
      ),
      ...orderedFields(setup?.fields).flatMap((field) => {
        const value = task.fields[field.id];
        if (
          !value ||
          hiddenFields.includes(field.id) ||
          (field.kind === "checkbox" && value !== "true")
        )
          return [];
        return {
          name: field.name,
          value: field.kind === "checkbox" ? "" : fieldWords(field, value),
        };
      }),
    ],
    assignee: who ? <TaskFace personId={who.id} /> : undefined,
    assigneeName: who?.name,
  };
}

/** A task as every list draws it. */
export function TaskItem({
  task,
  hidden,
  hiddenFields,
  mine,
  ...row
}: { task: SpaceTask } & LeftOut & Omit<TaskRowProps, keyof TaskFactsShown>) {
  return <TaskRow {...row} {...useFacts(task, { hidden, hiddenFields, mine })} />;
}

/** The same task on a board. */
export function BoardItem({
  task,
  hidden,
  hiddenFields,
  mine,
  ...card
}: { task: SpaceTask; checked?: boolean; onPress: () => void } & LeftOut & RowActions) {
  return <TaskCard {...card} {...useFacts(task, { hidden, hiddenFields, mine })} />;
}
