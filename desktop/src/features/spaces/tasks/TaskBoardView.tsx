import { Archive, Plus } from "lucide-react";
import { Button, TaskBoard, TaskBoardColumn, TaskCard } from "@misty/ui";
import { taskFacts, type TaskChipContext } from "./TaskFacts";
import type { TaskPeople } from "./TaskFace";
import { plainPress } from "./TaskList";
import type { TaskShown } from "@misty/work/tasks/task_display";
import type { ProjectField, SpaceTask, TaskLabel, TaskStatus } from "@misty/work/tasks/task_types";

export interface BoardColumn {
  id: string;
  title: string;
  kind: TaskStatus;
  tasks: SpaceTask[];
  count: number;
}

export function TaskBoardView({
  label,
  columns,
  all,
  sortedBy,
  onOpenTask,
  people,
  labels,
  selectedId,
  pickedIds,
  hidden,
  hiddenFields,
  fieldsOf,
  chips,
  movable,
  onPress,
  onCreate,
  onMove,
  onArchiveDone,
  menu,
}: {
  label: string;
  columns: BoardColumn[];
  all: SpaceTask[];
  sortedBy?: string;
  onOpenTask(taskId: string): void;
  people: TaskPeople;
  labels: TaskLabel[];
  selectedId: string | null;
  pickedIds: string[];
  hidden: TaskShown[];
  hiddenFields: string[];
  fieldsOf(task: SpaceTask): ProjectField[];
  chips: TaskChipContext;
  movable: boolean;
  onPress(task: SpaceTask, event: { metaKey: boolean; ctrlKey: boolean; shiftKey: boolean }): void;
  onCreate(column: BoardColumn): void;
  onMove(taskId: string, columnId: string, beforeId: string | null): void;
  onArchiveDone?(tasks: SpaceTask[]): void;
  menu(task: SpaceTask): React.ReactNode;
}) {
  return (
    <TaskBoard
      label={label}
      className="min-h-0 flex-1 px-4 pt-4 pb-4"
      onMove={movable ? (cardId, column, before) => onMove(cardId, column, before) : undefined}
      sortedBy={sortedBy}
    >
      {columns.map((column) => {
        const cards = column.tasks;
        const final = column.kind === "done";
        return (
          <TaskBoardColumn
            key={column.id}
            id={column.id}
            status={column.kind}
            title={column.title}
            count={column.count}
            onAdd={final ? undefined : () => onCreate(column)}
            action={
              final && onArchiveDone && cards.length
                ? {
                    label: "Archive all completed",
                    icon: Archive,
                    onSelect: () => onArchiveDone(cards),
                  }
                : undefined
            }
            addLabel="Add task"
            footer={
              final ? undefined : (
                <Button variant="quiet" size="sm" icon={Plus} onClick={() => onCreate(column)}>
                  Add task
                </Button>
              )
            }
          >
            {cards.map((task) => (
              <TaskCard
                key={task.id}
                id={task.id}
                {...taskFacts(task, people, labels, {
                  hidden,
                  hiddenFields,
                  fields: fieldsOf(task),
                  chips,
                  checked: pickedIds.includes(task.id),
                  subtasksOf: (parent) => all.filter((item) => item.parent_task_id === parent.id),
                  onOpenTask,
                  skipEmptyPriority: true,
                })}
                status={task.status}
                selected={task.id === selectedId}
                onOpen={(event) => onPress(task, event ?? plainPress)}
                menu={() => menu(task)}
              />
            ))}
          </TaskBoardColumn>
        );
      })}
    </TaskBoard>
  );
}
