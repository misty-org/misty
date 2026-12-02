import { useCallback, useEffect, useRef, useState } from "react";
import { notify } from "@misty/ui";
import { tasksAPI } from "./tasks_api";
import { useTaskEvents } from "./use_tasks";
import { branchName } from "./TaskMenus";
import { taskViewKey, type TaskViewAction } from "./task_keys";
import type { SpaceTask, TaskChange, TaskDetail, TaskRelationKind } from "./task_types";
import type { TaskViewProps } from "./TaskPanel";

export function useTaskDetail(spaceId: string, taskId: string) {
  const [detail, setDetail] = useState<TaskDetail | null>(null);
  const [failed, setFailed] = useState(false);
  const load = useCallback(() => {
    setFailed(false);
    tasksAPI.task(spaceId, taskId).then(
      (next) => setDetail(next),
      () => setFailed(true),
    );
  }, [spaceId, taskId]);
  useEffect(() => {
    setDetail(null);
    load();
  }, [load]);
  useTaskEvents(spaceId, (event) => {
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
    const change = (next: TaskChange) =>
      void props.onUpdate(current, next).catch((error: unknown) =>
        notify({
          message: error instanceof Error ? error.message : "That change didn't save.",
          tone: "error",
        }),
      );
    switch (action) {
      case "status":
      case "priority":
      case "assignee":
      case "labels":
      case "due":
      case "project":
        click(action);
        break;
      case "assign_me":
        change({ assignee_user_id: props.me, assignee_agent_id: "" });
        notify({ message: "Assigned to you" });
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
      case "copy_branch":
        props.onCopy(branchName(current), "Branch name");
        break;
      case "copy_markdown":
        props.onCopy(
          current.description.trim()
            ? `# ${current.key} ${current.title}\n\n${current.description.trim()}`
            : `# ${current.key} ${current.title}`,
          "Markdown",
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
