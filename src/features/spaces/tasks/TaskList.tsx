import { Plus } from "lucide-react";
import { useState } from "react";
import { Button, SectionHeading, TaskRow, TaskStatusMark, taskStatusName } from "@misty/ui";
import { taskFacts } from "./TaskFacts";
import type { TaskPeople } from "./TaskFace";
import type { SpaceTask, TaskLabel, TaskStatus } from "./task_types";

const shown: TaskStatus[] = ["in_progress", "in_review", "todo"];

export function TaskList({
  tasks,
  closed,
  closedMore,
  backlog,
  people,
  labels,
  selectedId,
  onOpen,
  onCreate,
  onLoadClosed,
  menu,
}: {
  tasks: SpaceTask[];
  closed: SpaceTask[] | undefined;
  closedMore: boolean;
  backlog: SpaceTask[];
  people: TaskPeople;
  labels: TaskLabel[];
  selectedId: string | null;
  onOpen(task: SpaceTask): void;
  onCreate(status: TaskStatus): void;
  onLoadClosed(more: boolean): void;
  menu(task: SpaceTask): React.ReactNode;
}) {
  const [folded, setFolded] = useState<Record<string, boolean>>({ backlog: true, closed: true });
  const row = (task: SpaceTask) => (
    <TaskRow
      key={task.id}
      {...taskFacts(task, people, labels)}
      status={task.status}
      selected={task.id === selectedId}
      onOpen={() => onOpen(task)}
      menu={() => menu(task)}
      data-task-id={task.id}
    />
  );
  const group = (
    key: string,
    status: TaskStatus,
    title: string,
    items: SpaceTask[],
    foldable: boolean,
  ) => {
    const open = !foldable || !folded[key];
    return (
      <section key={key} className="flex flex-col">
        <SectionHeading
          title={title}
          mark={<TaskStatusMark status={status} bare />}
          count={items.length}
          as="h3"
          action={{ label: "New task", icon: Plus, onSelect: () => onCreate(status) }}
          {...(foldable
            ? {
                open,
                onOpenChange: (next: boolean) =>
                  setFolded((previous) => ({ ...previous, [key]: !next })),
              }
            : {})}
        />
        {open ? items.map(row) : null}
      </section>
    );
  };
  return (
    <div className="flex flex-col gap-2 px-2 pt-2 pb-10">
      {shown.map((status) =>
        group(
          status,
          status,
          taskStatusName(status),
          tasks.filter((task) => task.status === status),
          false,
        ),
      )}
      {group("backlog", "backlog", "Backlog", backlog, true)}
      <section className="flex flex-col">
        <SectionHeading
          title="Done"
          mark={<TaskStatusMark status="done" bare />}
          as="h3"
          open={!folded.closed}
          onOpenChange={(next) => {
            setFolded((previous) => ({ ...previous, closed: !next }));
            if (next && !closed) onLoadClosed(false);
          }}
        />
        {!folded.closed && closed ? closed.map(row) : null}
        {!folded.closed && closedMore ? (
          <div className="px-2 py-1">
            <Button variant="quiet" size="sm" onClick={() => onLoadClosed(true)}>
              Show more
            </Button>
          </div>
        ) : null}
      </section>
    </div>
  );
}
