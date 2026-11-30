import { Plus } from "lucide-react";
import { Button, TaskBoard, TaskBoardColumn, TaskCard, taskStatusName } from "@misty/ui";
import { taskFacts } from "./TaskFacts";
import type { TaskPeople } from "./TaskFace";
import type { SpaceTask, TaskLabel, TaskStatus } from "./task_types";

const columns: TaskStatus[] = ["todo", "in_progress", "in_review", "done"];

export function TaskBoardView({
  label,
  tasks,
  done,
  doneCount,
  people,
  labels,
  selectedId,
  onOpen,
  onCreate,
  onMove,
  menu,
}: {
  label: string;
  tasks: SpaceTask[];
  done: SpaceTask[];
  doneCount: number;
  people: TaskPeople;
  labels: TaskLabel[];
  selectedId: string | null;
  onOpen(task: SpaceTask): void;
  onCreate(status: TaskStatus): void;
  onMove(taskId: string, status: TaskStatus, beforeId: string | null): void;
  menu(task: SpaceTask): React.ReactNode;
}) {
  const cardsFor = (status: TaskStatus) =>
    status === "done" ? done : tasks.filter((task) => task.status === status);
  return (
    <TaskBoard
      label={label}
      className="h-full px-4 pt-2 pb-4"
      onMove={(cardId, column, before) => onMove(cardId, column as TaskStatus, before)}
    >
      {columns.map((status) => {
        const cards = cardsFor(status);
        return (
          <TaskBoardColumn
            key={status}
            id={status}
            status={status}
            title={taskStatusName(status)}
            count={status === "done" ? doneCount : cards.length}
            onAdd={status === "done" ? undefined : () => onCreate(status)}
            addLabel="New task"
            footer={
              status === "todo" ? (
                <Button variant="quiet" size="sm" icon={Plus} onClick={() => onCreate("todo")}>
                  New task
                </Button>
              ) : undefined
            }
          >
            {cards.map((task) => (
              <TaskCard
                key={task.id}
                id={task.id}
                {...taskFacts(task, people, labels)}
                status={task.status}
                selected={task.id === selectedId}
                onOpen={() => onOpen(task)}
                menu={() => menu(task)}
              />
            ))}
          </TaskBoardColumn>
        );
      })}
    </TaskBoard>
  );
}
