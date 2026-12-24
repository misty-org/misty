import { Archive, Plus } from "lucide-react";
import { Button, SectionHeading, TaskGroupCard, TaskRow, TaskStatusMark } from "@misty/ui";
import { taskFacts, type TaskChipContext } from "./TaskFacts";
import type { TaskPeople } from "./TaskFace";
import type { TaskShown } from "@misty/work/tasks/task_display";
import type { ProjectField, SpaceTask, TaskLabel, TaskStatus } from "@misty/work/tasks/task_types";

export const plainPress = { metaKey: false, ctrlKey: false, shiftKey: false };

export interface TaskListGroup {
  key: string;
  status: TaskStatus;
  title: string;
  tasks: SpaceTask[];
  onAdd?(): void;
  onArchiveDone?(): void;
  more?: { onMore(): void };
  onOpenGroup?(): void;
  plain?: boolean;
  loaded?: boolean;
}

export function TaskList({
  groups,
  all,
  people,
  labels,
  selectedId,
  pickedIds,
  focusedId,
  folded,
  expanded,
  hidden,
  hiddenFields,
  fieldsOf,
  chips,
  onFold,
  onExpand,
  onPress,
  menu,
}: {
  groups: TaskListGroup[];
  all: SpaceTask[];
  people: TaskPeople;
  labels: TaskLabel[];
  selectedId: string | null;
  pickedIds: string[];
  focusedId: string | null;
  folded: string[];
  expanded: string[];
  hidden: TaskShown[];
  hiddenFields: string[];
  fieldsOf(task: SpaceTask): ProjectField[];
  chips: TaskChipContext;
  onFold(key: string, open: boolean): void;
  onExpand(taskId: string, open: boolean): void;
  onPress(task: SpaceTask, event: { metaKey: boolean; ctrlKey: boolean; shiftKey: boolean }): void;
  menu(task: SpaceTask): React.ReactNode;
}) {
  const childrenOf = (parentId: string) => all.filter((task) => task.parent_task_id === parentId);
  const row = (task: SpaceTask, depth: number, path: string, byStatus = false): React.ReactNode => {
    const kids = task.subtask_count ? childrenOf(task.id) : [];
    const open = expanded.includes(task.id);
    return (
      <div key={`${path}${task.id}`} className="flex flex-col">
        <TaskRow
          {...taskFacts(task, people, labels, {
            hidden,
            hiddenFields,
            fields: fieldsOf(task),
            chips,
            checked: pickedIds.includes(task.id),
            subtasksOf: (parent) => childrenOf(parent.id),
            onOpenTask: (taskId) => {
              const child = all.find((item) => item.id === taskId);
              if (child) onPress(child, plainPress);
            },
          })}
          status={task.status}
          hideStatus={byStatus && depth === 0}
          depth={depth}
          foldGutter
          alignEnd
          fold={
            kids.length && depth < 6
              ? { open, onToggle: () => onExpand(task.id, !open) }
              : undefined
          }
          selected={task.id === selectedId || task.id === focusedId}
          onOpen={(event) => onPress(task, event ?? plainPress)}
          menu={() => menu(task)}
          data-task-id={depth ? undefined : task.id}
        />
        {open ? kids.map((kid) => row(kid, depth + 1, `${path}${task.id}/`)) : null}
      </div>
    );
  };
  return (
    <div className="flex w-full min-w-0 flex-col gap-5 px-4 pt-4 pb-5">
      {groups.map((group) => {
        const known = group.loaded !== false;
        if (known && !group.tasks.length) return null;
        const open = !folded.includes(group.key);
        return (
          <TaskGroupCard
            key={group.key}
            open={open}
            data-task-group={group.key}
            header={
              <SectionHeading
                kind="label"
                title={group.title}
                mark={group.plain ? undefined : <TaskStatusMark status={group.status} bare />}
                count={known ? group.tasks.length : undefined}
                as="h3"
                open={open}
                onOpenChange={(next) => {
                  onFold(group.key, next);
                  if (next) group.onOpenGroup?.();
                }}
                action={
                  group.onArchiveDone
                    ? {
                        label: "Archive all completed",
                        icon: Archive,
                        onSelect: group.onArchiveDone,
                      }
                    : group.onAdd
                      ? { label: "New task", icon: Plus, onSelect: group.onAdd }
                      : undefined
                }
              />
            }
          >
            {open ? group.tasks.map((task) => row(task, 0, "", !group.plain)) : null}
            {open && group.more ? (
              <div className="px-2 py-1">
                <Button variant="quiet" size="sm" onClick={group.more.onMore}>
                  Show more
                </Button>
              </div>
            ) : null}
          </TaskGroupCard>
        );
      })}
    </div>
  );
}
