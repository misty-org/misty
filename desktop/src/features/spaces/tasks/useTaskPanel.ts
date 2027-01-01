import { useCallback, useEffect, useRef, useState } from "react";
import { notify } from "@misty-ui/desktop";
import { tasksAPI } from "./tasksApi";
import { useTaskEvents } from "./useTasks";
import { taskViewKey, type TaskViewAction } from "./taskKeys";
import type {
  SpaceTask,
  TaskChange,
  TaskDetail,
  TaskRelationKind,
} from "@misty/core/tasks/taskTypes";
import type { TaskViewProps } from "./TaskPanel";
import { taskBranch, taskMarkdown } from "@misty/core/tasks/taskCopy";
import { taskPrompt } from "@misty/core/tasks/taskPrompt";

/** The last tasks that were opened, so that going back to one shows it at once. */
const opened = new Map<string, TaskDetail>();
const openedLimit = 60;

export function useTaskDetail(spaceId: string, taskId: string) {
  const [detail, setDetail] = useState<TaskDetail | null>(() => opened.get(taskId) ?? null);
  const [failed, setFailed] = useState(false);
  const load = useCallback(() => {
    setFailed(false);
    tasksAPI.task(spaceId, taskId).then(
      (next) => {
        opened.delete(taskId);
        opened.set(taskId, next);
        const [oldest] = opened.keys();
        if (opened.size > openedLimit && oldest) opened.delete(oldest);
        setDetail(next);
      },
      () => setFailed(true),
    );
  }, [spaceId, taskId]);
  useEffect(load, [load]);
  useTaskEvents([spaceId], (event) => {
    const about = String(event.payload.task_id ?? "");
    const changed = event.payload.task as SpaceTask | undefined;
    if (about === taskId || changed?.parent_task_id === taskId) load();
    else if (detail?.relations.some((relation) => relation.task.id === about)) load();
  });
  return { detail, failed, load };
}

export function useTaskKeys(
  props: TaskViewProps,
  current: SpaceTask,
  detail: TaskDetail | null,
  title: React.RefObject<HTMLTextAreaElement | null>,
  setPicker: (kind: TaskRelationKind | "parent" | null) => void,
  setAddingLink: (adding: boolean) => void,
  setAddingSubtask: (adding: boolean) => void,
) {
  const pending = useRef<string | null>(null);
  return (event: React.KeyboardEvent<HTMLElement>) => {
    const action: TaskViewAction | null = taskViewKey(event, pending);
    if (!action) return;
    event.preventDefault();
    event.stopPropagation();
    const root = event.currentTarget;
    const click = (field: string) =>
      root.querySelector<HTMLElement>(`[data-task-field="${field}"]`)?.click();
    const change = (next: TaskChange) => void props.onUpdate(current, next).catch(() => undefined);
    switch (action) {
      case "status":
      case "priority":
      case "assignee":
      case "labels":
      case "due":
      case "team":
      case "project":
      case "milestone":
      case "cycle":
      case "estimate":
        click(action);
        break;
      case "assign_me":
        change({ assignee_user_id: props.me });
        notify({ message: "Assigned to you" });
        break;
      case "follow":
        props.onFollow(!props.followed);
        notify({
          message: props.followed ? "You won't hear about it" : "You'll hear about it",
        });
        break;
      case "clear_due":
        change({ due_on: "" });
        break;
      case "rename":
        title.current?.focus();
        title.current?.select();
        break;
      case "describe":
        root.querySelector<HTMLElement>('[data-task-field="description"] .ProseMirror')?.focus();
        break;
      case "comment":
        root.querySelector<HTMLElement>('[data-task-field="comment"] .ProseMirror')?.focus();
        break;
      case "subtask":
        setAddingSubtask(true);
        break;
      case "blocked_by":
      case "blocks":
      case "related":
      case "duplicate":
        setPicker(action);
        break;
      case "set_parent":
        setPicker("parent");
        break;
      case "link":
        setAddingLink(true);
        break;
      case "parent_task": {
        const parent = detail?.ancestors[detail.ancestors.length - 1];
        if (parent) props.onOpenTask(parent.id);
        break;
      }
      case "first_subtask":
        if (detail?.subtasks[0]) props.onOpenTask(detail.subtasks[0].id);
        break;
      case "copy_key":
        props.onCopy(current.key, "Key");
        break;
      case "copy_link":
        props.onCopy(props.linkOf(current), "Link");
        break;
      case "copy_title":
        props.onCopy(current.title, "Title");
        break;
      case "copy_markdown":
        props.onCopy(taskMarkdown(current), "Markdown");
        break;
      case "copy_branch":
        props.onCopy(taskBranch(current), "Branch name");
        break;
      case "copy_prompt":
        props.onCopy(
          taskPrompt(
            current,
            props.teams.find((team) => team.id === current.team_id),
          ),
          "Prompt",
        );
        break;
      case "delete":
        props.onDelete(current);
        break;
      case "next":
        props.onStep(1);
        break;
      case "previous":
        props.onStep(-1);
        break;
      case "close":
        props.onClose();
        break;
    }
  };
}
