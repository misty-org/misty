import {
  BottomSheet,
  Button,
  Icon,
  MonthGrid,
  OptionRow,
  PriorityMark,
  TagDot,
  TaskStatusMark,
  addDays,
  dayString,
  taskPriorities,
  taskPriorityName,
  taskStatusName,
  taskStatuses,
  weekStartOf,
  type DayString,
} from "@misty/ui-native";
import * as Clipboard from "expo-clipboard";
import {
  Archive,
  ArchiveRestore,
  CalendarDays,
  CalendarRange,
  CircleDot,
  CircleUserRound,
  Copy,
  FolderKanban,
  SignalHigh,
  Tag,
  type LucideIcon,
} from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useChats } from "@/model/chat_store";
import { taskKey, useTasks } from "@/model/task_store";
import type { Task, TaskChange, TaskFields } from "@/model/task_types";
import { TaskFace } from "./TaskFace";
import { plainDay } from "./due";

export type TaskField = "status" | "priority" | "assignee" | "labels" | "start" | "due" | "project";

const fieldNames: Record<TaskField, string> = {
  status: "Status",
  priority: "Priority",
  assignee: "Assignee",
  labels: "Labels",
  start: "Start date",
  due: "Due date",
  project: "Project",
};
const fieldIcons: Record<TaskField, LucideIcon> = {
  status: CircleDot,
  priority: SignalHigh,
  assignee: CircleUserRound,
  labels: Tag,
  start: CalendarRange,
  due: CalendarDays,
  project: FolderKanban,
};

/**
 * Changes one thing about a task, made or not. `menu` lists several to pick from first, in this same
 * sheet, since iOS won't raise a second sheet while the first is still leaving.
 */
export function TaskFieldSheet({
  field,
  task,
  menu = [],
  onChange,
  onClose,
}: {
  /** What is open. Nothing is while it is undefined. */
  field?: TaskField | "menu";
  task: TaskFields | Task;
  menu?: readonly TaskField[];
  onChange: (change: TaskChange) => void;
  onClose: () => void;
}) {
  const [chosen, setChosen] = useState<TaskField>();
  const [month, setMonth] = useState<DayString>();
  // Keeps what it showed while it slides away.
  const [last, setLast] = useState(field);
  if (field !== last && field) {
    setLast(field);
    setChosen(undefined);
  }
  const [wasOpen, setWasOpen] = useState(false);
  if (Boolean(field) !== wasOpen) {
    setWasOpen(Boolean(field));
    if (field) {
      setChosen(undefined);
      setMonth(undefined);
    }
  }
  const { projects, labels } = useTasks();
  const { people, spaces } = useChats();
  const shown = chosen ?? last;
  const spaceId = projects.find((project) => project.id === task.projectId)?.spaceId;
  const existing = "id" in task ? task : undefined;

  const pick = (change: TaskChange) => {
    onChange(change);
    onClose();
  };

  const body = () => {
    switch (shown) {
      case "menu":
        return (
          <>
            {menu.map((item) => (
              <OptionRow key={item} label={item === "project" ? "Move to project" : fieldNames[item]} mark={<Icon icon={fieldIcons[item]} color="cream-muted" />} onPress={() => setChosen(item)} />
            ))}
            {existing ? (
              <>
                <OptionRow
                  label="Copy key"
                  detail={taskKey(existing, projects)}
                  mark={<Icon icon={Copy} color="cream-muted" />}
                  onPress={() => {
                    void Clipboard.setStringAsync(taskKey(existing, projects));
                    onClose();
                  }}
                />
                <OptionRow
                  label={existing.archived ? "Bring back" : "Archive"}
                  mark={<Icon icon={existing.archived ? ArchiveRestore : Archive} color="cream-muted" />}
                  onPress={() => pick({ archived: !existing.archived })}
                />
              </>
            ) : null}
          </>
        );
      case "status":
        return taskStatuses.map((status) => (
          <OptionRow key={status} label={taskStatusName(status)} mark={<TaskStatusMark status={status} bare />} selected={status === task.status} onPress={() => pick({ status })} />
        ));
      case "priority":
        return taskPriorities.map((priority) => (
          <OptionRow key={priority} label={taskPriorityName(priority)} mark={<PriorityMark priority={priority} bare />} selected={priority === task.priority} onPress={() => pick({ priority })} />
        ));
      case "assignee": {
        const members = spaces.find((space) => space.id === spaceId)?.memberIds ?? [];
        return (
          <>
            <OptionRow label="No one" mark={<TaskFace size="sm" />} selected={!task.assigneeId} onPress={() => pick({ assigneeId: undefined })} />
            {people
              .filter((person) => members.includes(person.id) && !person.ownerId)
              .map((person) => (
                <OptionRow
                  key={person.id}
                  label={person.name}
                  mark={<TaskFace personId={person.id} size="sm" />}
                  selected={person.id === task.assigneeId}
                  onPress={() => pick({ assigneeId: person.id })}
                />
              ))}
          </>
        );
      }
      case "labels":
        return labels
          .filter((label) => label.spaceId === spaceId)
          .map((label) => {
            const on = task.labelIds.includes(label.id);
            return (
              <OptionRow
                key={label.id}
                many
                label={label.name}
                mark={<View className="size-4 items-center justify-center"><TagDot color={label.color} /></View>}
                selected={on}
                onPress={() => onChange({ labelIds: on ? task.labelIds.filter((id) => id !== label.id) : [...task.labelIds, label.id] })}
              />
            );
          });
      case "project":
        return projects
          // A task stays in its Space, where its people and labels are. A new one can go anywhere.
          .filter((project) => !existing || project.spaceId === spaceId)
          .map((project) => (
            <OptionRow
              key={project.id}
              label={project.name}
              detail={existing ? undefined : spaces.find((space) => space.id === project.spaceId)?.name}
              mark={<Icon icon={FolderKanban} color="cream-muted" />}
              selected={project.id === task.projectId}
              onPress={() => pick({ projectId: project.id })}
            />
          ));
      case "start":
      case "due": {
        const due = shown === "due";
        const value = due ? task.dueOn : task.startOn;
        const min = due ? task.startOn : undefined;
        const max = due ? undefined : task.dueOn;
        const now = new Date();
        const set = (day: DayString | undefined) => pick(due ? { dueOn: day } : { startOn: day });
        const quick: [string, Date][] = [
          ["Today", now],
          ["Tomorrow", addDays(now, 1)],
          ["Next week", addDays(weekStartOf(now, 1), 7)],
        ];
        return (
          <>
            {quick
              .map(([label, date]) => [label, dayString(date)] as const)
              .filter(([, day]) => !(min && day < min) && !(max && day > max))
              .map(([label, day]) => (
                <OptionRow key={label} label={label} detail={plainDay(day)} mark={<Icon icon={CalendarDays} color="cream-muted" />} onPress={() => set(day)} />
              ))}
            <View className="pt-2">
              <MonthGrid month={month ?? value ?? dayString(now)} onMonthChange={setMonth} value={value} min={min} max={max} onPick={set} />
            </View>
          </>
        );
      }
      default:
        return null;
    }
  };

  const dated = shown === "due" ? task.dueOn : shown === "start" ? task.startOn : undefined;
  return (
    <BottomSheet
      open={Boolean(field)}
      onClose={onClose}
      label={shown && shown !== "menu" ? fieldNames[shown] : "Task actions"}
      title={shown === "due" || shown === "start" ? fieldNames[shown] : undefined}
      footer={
        <View className="flex-row gap-2 px-3 pt-2">
          {dated ? (
            <Button
              size="lg"
              variant="quiet"
              label="Clear"
              className="flex-1"
              onPress={() => pick(shown === "due" ? { dueOn: undefined } : { startOn: undefined })}
            />
          ) : null}
          <Button size="lg" variant="secondary" label={shown === "labels" ? "Done" : "Cancel"} className="flex-1" onPress={onClose} />
        </View>
      }
    >
      {body()}
    </BottomSheet>
  );
}
