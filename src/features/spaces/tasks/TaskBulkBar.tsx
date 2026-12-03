import {
  Archive,
  ArrowDownToLine,
  ArrowUpFromLine,
  CalendarDays,
  Tag,
  Trash2,
  X,
} from "lucide-react";
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  FramedBar,
  MenuTrigger,
  SearchablePicker,
  TaskStatusMark,
  Text,
  ToolbarDivider,
} from "@misty/ui";
import type { TaskPeople } from "./TaskFace";
import { DueMenuItems, LabelMenuItems, assigneeChange } from "./TaskMenus";
import { assigneeOptions, priorityOptions, statusOptions } from "./TaskProperties";
import type { TaskChange, TaskLabel, TaskPriority, TaskStatus } from "./task_types";

export function TaskBulkBar({
  count,
  people,
  labels,
  backlog,
  canManage,
  onChange,
  onAddLabel,
  onArchive,
  onDelete,
  onClear,
}: {
  count: number;
  people: TaskPeople;
  labels: TaskLabel[];
  backlog: boolean;
  canManage: boolean;
  onChange(change: TaskChange): void;
  onAddLabel(labelId: string): void;
  onArchive(): void;
  onDelete(): void;
  onClear(): void;
}) {
  return (
    <FramedBar
      start={
        <div className="flex min-w-0 items-center gap-1">
          <Text size="control" weight="medium" className="shrink-0">
            {count === 1 ? "1 task picked" : `${count} tasks picked`}
          </Text>
          <Button variant="quiet" size="sm" icon={X} onClick={onClear}>
            Clear
          </Button>
        </div>
      }
    >
      {backlog ? null : (
        <SearchablePicker
          label="Status"
          value=""
          options={statusOptions()}
          searchLabel="Change status…"
          emptyLabel="No status matches"
          onPick={(status) => onChange({ status: status as TaskStatus })}
          trigger={
            <Button
              variant="quiet"
              icon={<TaskStatusMark status="in_progress" bare />}
              data-bulk-field="status"
            >
              Status
            </Button>
          }
        />
      )}
      <SearchablePicker
        label="Priority"
        value=""
        options={priorityOptions()}
        searchLabel="Set priority…"
        emptyLabel="No priority matches"
        onPick={(priority) => onChange({ priority: priority as TaskPriority })}
        trigger={
          <Button variant="quiet" data-bulk-field="priority">
            Priority
          </Button>
        }
      />
      <SearchablePicker
        label="Assignee"
        value=""
        options={assigneeOptions(people)}
        searchLabel="Assign to…"
        emptyLabel="Nobody matches"
        onPick={(value) => onChange(assigneeChange(value))}
        trigger={
          <Button variant="quiet" data-bulk-field="assignee">
            Assignee
          </Button>
        }
      />
      {labels.length ? (
        <DropdownMenu>
          <MenuTrigger label="Add label" icon={Tag} data-bulk-field="labels" />
          <DropdownMenuContent align="end">
            <LabelMenuItems labels={labels} picked={[]} onToggle={(id) => onAddLabel(id)} />
          </DropdownMenuContent>
        </DropdownMenu>
      ) : null}
      <DropdownMenu>
        <MenuTrigger label="Due date" icon={CalendarDays} />
        <DropdownMenuContent align="end">
          <DueMenuItems value="x" onPick={(due_on) => onChange({ due_on })} />
        </DropdownMenuContent>
      </DropdownMenu>
      <ToolbarDivider />
      <Button
        variant="quiet"
        icon={backlog ? ArrowUpFromLine : ArrowDownToLine}
        onClick={() => onChange({ status: backlog ? "todo" : "backlog" })}
      >
        {backlog ? "Move to board" : "Move to backlog"}
      </Button>
      {canManage ? (
        <>
          <Button variant="quiet" icon={Archive} onClick={onArchive}>
            Archive
          </Button>
          <Button variant="danger" icon={Trash2} onClick={onDelete}>
            Delete
          </Button>
        </>
      ) : null}
    </FramedBar>
  );
}
