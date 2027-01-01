import { cycleDays, cycleName, cyclesInOrder } from "@misty/core/tasks/cycles";
import { estimateChoices } from "@misty/core/tasks/estimates";
import {
  statusChoiceChange,
  statusChoices,
  statusChoiceValue,
} from "@misty/core/tasks/taskColumns";
import type { TaskDraft } from "@misty/core/tasks/taskDraft";
import type { TaskChange } from "@misty/core/tasks/taskTypes";
import {
  BottomSheet,
  Button,
  Icon,
  OptionRow,
  PriorityMark,
  taskPriorities,
  taskPriorityName,
  TaskStatusMark,
} from "@misty-ui/mobile";
import {
  Box,
  CalendarDays,
  CalendarRange,
  CircleDot,
  CircleUserRound,
  Diamond,
  FolderKanban,
  IterationCcw,
  Repeat,
  SignalHigh,
  Tag,
  type LucideIcon,
} from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useShallow } from "zustand/react/shallow";
import { useChats } from "@/state/chatStore";
import { isActive, useTeam, useSetup, useTasks } from "@/state/taskStore";
import { DayChoices } from "./fields/DayChoices";
import { FieldChoices } from "./fields/FieldChoices";
import { LabelChoices } from "./fields/LabelChoices";
import { RepeatChoices } from "./fields/RepeatChoices";
import { ProjectMark } from "./ProjectMark";
import { TaskFace } from "./TaskFace";
import { TeamMark } from "./TeamMark";

/** What can be set on a task. A team's own fields go by their ID. */
export type TaskField =
  | "status"
  | "priority"
  | "assignee"
  | "labels"
  | "start"
  | "due"
  | "repeat"
  | "project"
  | "cycle"
  | "estimate"
  | "team"
  | `field:${string}`;
type PlainField = Exclude<TaskField, `field:${string}`>;

export const fieldNames: Record<PlainField, string> = {
  status: "Status",
  priority: "Priority",
  assignee: "Assignee",
  labels: "Labels",
  start: "Start date",
  due: "Due date",
  repeat: "Repeat",
  project: "Project",
  cycle: "Cycle",
  estimate: "Estimate",
  team: "Team",
};
export const fieldIcons: Record<PlainField, LucideIcon> = {
  status: CircleDot,
  priority: SignalHigh,
  assignee: CircleUserRound,
  labels: Tag,
  start: CalendarRange,
  due: CalendarDays,
  repeat: Repeat,
  project: Box,
  cycle: IterationCcw,
  estimate: Diamond,
  team: FolderKanban,
};

/** Changes one thing about a task, made or not. Nothing is open while `field` is undefined. */
export function TaskFieldSheet({
  field,
  task,
  mixed,
  onChange,
  onMove,
  onClose,
}: {
  field?: TaskField;
  task: Omit<TaskDraft, "title" | "description">;
  /** It stands for several tasks that differ, so nothing is shown as picked. */
  mixed?: boolean;
  onChange: (change: TaskChange) => void;
  onMove: (teamId: string) => void;
  onClose: () => void;
}) {
  // Keeps what it showed while it slides away, and starts afresh each time it opens.
  const [{ shown, opens }, setShown] = useState({ shown: field, opens: 0 });
  const [wasOpen, setWasOpen] = useState(false);
  if (Boolean(field) !== wasOpen) {
    setWasOpen(Boolean(field));
    if (field) setShown({ shown: field, opens: opens + 1 });
  }
  const { teams, projects, cycles } = useTasks(
    useShallow(({ teams, projects, cycles }) => ({ teams, projects, cycles })),
  );
  const { people, spaces } = useChats();
  const spaceId = useTeam(task.team_id)?.space_id ?? "";
  const setup = useSetup(task.team_id);
  const own = setup?.fields.find((item) => `field:${item.id}` === shown);
  const pick = (change: TaskChange) => {
    onChange(change);
    onClose();
  };

  const body = () => {
    if (own) {
      const set = (value: string): TaskChange => ({ fields: { [own.id]: value } });
      return (
        <FieldChoices
          field={own}
          value={task.fields[own.id] ?? ""}
          onPick={(value) => pick(set(value))}
          onChange={(value) => onChange(set(value))}
        />
      );
    }
    switch (shown) {
      case "status": {
        const now = statusChoiceValue(task, setup);
        return statusChoices(setup).map((choice) => (
          <OptionRow
            key={choice.value}
            label={choice.label}
            mark={<TaskStatusMark status={choice.kind} bare />}
            selected={!mixed && choice.value === now}
            onPress={() => pick(statusChoiceChange(choice.value))}
          />
        ));
      }
      case "priority":
        return taskPriorities.map((priority) => (
          <OptionRow
            key={priority}
            label={taskPriorityName(priority)}
            mark={<PriorityMark priority={priority} bare />}
            selected={!mixed && priority === task.priority}
            onPress={() => pick({ priority })}
          />
        ));
      case "assignee": {
        const inside = spaces.find((space) => space.id === spaceId)?.memberIds ?? [];
        return (
          <>
            <OptionRow
              label="No one"
              mark={<TaskFace size="sm" />}
              selected={!mixed && !task.assignee_user_id}
              onPress={() => pick({ assignee_user_id: "" })}
            />
            {people
              .filter((person) => inside.includes(person.id) && !person.ownerId)
              .map(({ id, name }) => (
                <OptionRow
                  key={id}
                  label={name}
                  mark={<TaskFace personId={id} size="sm" />}
                  selected={!mixed && id === task.assignee_user_id}
                  onPress={() => pick({ assignee_user_id: id })}
                />
              ))}
          </>
        );
      }
      case "labels":
        return (
          <LabelChoices
            spaceId={spaceId}
            picked={task.label_ids}
            onChange={(label_ids) => onChange({ label_ids })}
          />
        );
      case "project":
        return (
          <>
            <OptionRow
              label="No project"
              mark={<Icon icon={fieldIcons.project} color="cream-muted" />}
              selected={!mixed && !task.project_id}
              onPress={() => pick({ project_id: "" })}
            />
            {projects
              .filter(
                (project) =>
                  project.id === task.project_id ||
                  (!project.archived_at && project.team_ids.includes(task.team_id)),
              )
              .map(({ id, name }) => (
                <OptionRow
                  key={id}
                  label={name}
                  mark={<ProjectMark id={id} />}
                  selected={!mixed && id === task.project_id}
                  onPress={() => pick({ project_id: id })}
                />
              ))}
          </>
        );
      case "cycle": {
        const { current, upcoming, past } = cyclesInOrder(cycles, task.team_id);
        return (
          <>
            <OptionRow
              label="No cycle"
              selected={!mixed && !task.cycle_id}
              onPress={() => pick({ cycle_id: "" })}
            />
            {[
              ...(current ? [current] : []),
              ...upcoming,
              ...past.filter((cycle) => cycle.id === task.cycle_id),
            ].map((cycle) => (
              <OptionRow
                key={cycle.id}
                label={cycleName(cycle)}
                line={cycleDays(cycle)}
                detail={cycle === current ? "Now" : undefined}
                selected={!mixed && cycle.id === task.cycle_id}
                onPress={() => pick({ cycle_id: cycle.id })}
              />
            ))}
          </>
        );
      }
      case "estimate":
        return (
          <>
            <OptionRow
              label="No estimate"
              selected={!mixed && task.estimate === undefined}
              onPress={() => pick({ estimate: null })}
            />
            {estimateChoices(setup?.estimates ?? "").map(({ value, label }) => (
              <OptionRow
                key={value}
                label={label}
                selected={!mixed && value === task.estimate}
                onPress={() => pick({ estimate: value })}
              />
            ))}
          </>
        );
      case "team":
        return (
          teams
            // A task stays in its Space, where its people and labels are.
            .filter((team) => isActive(team) && team.space_id === spaceId)
            .map((team) => (
              <OptionRow
                key={team.id}
                label={team.name}
                mark={<TeamMark id={team.id} />}
                selected={team.id === task.team_id}
                onPress={() => {
                  onClose();
                  if (team.id !== task.team_id) onMove(team.id);
                }}
              />
            ))
        );
      case "start":
        return (
          <DayChoices
            value={task.start_on}
            max={task.due_on}
            onPick={(start_on) => pick({ start_on })}
          />
        );
      case "due":
        return (
          <DayChoices
            value={task.due_on}
            min={task.start_on}
            onPick={(due_on) => pick({ due_on })}
          />
        );
      case "repeat":
        return (
          <RepeatChoices value={task.recurrence} onPick={(recurrence) => pick({ recurrence })} />
        );
      default:
        return null;
    }
  };

  const clears: TaskChange | undefined =
    shown === "due" && task.due_on
      ? { due_on: "" }
      : shown === "start" && task.start_on
        ? { start_on: "" }
        : own && task.fields[own.id] && !own.required
          ? { fields: { [own.id]: "" } }
          : undefined;
  const name = own?.name ?? (shown ? fieldNames[shown as PlainField] : "");
  return (
    <BottomSheet
      open={Boolean(field)}
      onClose={onClose}
      label={name}
      title={own || shown === "due" || shown === "start" || shown === "repeat" ? name : undefined}
      footer={
        <View className="flex-row gap-2 px-3 pt-2">
          {clears ? (
            <Button
              size="lg"
              variant="quiet"
              label="Clear"
              className="flex-1"
              onPress={() => pick(clears)}
            />
          ) : null}
          <Button
            size="lg"
            variant="secondary"
            label={shown === "labels" || own?.kind === "multiselect" ? "Done" : "Cancel"}
            className="flex-1"
            onPress={onClose}
          />
        </View>
      }
    >
      <View key={opens}>{body()}</View>
    </BottomSheet>
  );
}
