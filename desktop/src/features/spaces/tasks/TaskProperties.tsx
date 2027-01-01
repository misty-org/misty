import { createContext, useContext } from "react";
import { CalendarDays, CalendarRange, Repeat, Tag } from "lucide-react";
import {
  Badge,
  Button,
  PriorityMark,
  SearchablePicker,
  SectionHeading,
  TaskStatusMark,
  Text,
  tagToneItem,
  taskPriorities,
  taskPriorityName,
  taskStatuses,
  taskStatusName,
  type ButtonIcon,
} from "@misty-ui/desktop";
import { teamIcon } from "./TeamOptions";
import { assigneeName, TaskPersonFace, type TaskPeople } from "./TaskFace";
import { assigneeChange, assigneeValue } from "./TaskMenus";
import { dueState, dueWords, plainDay } from "@misty/core/tasks/taskDates";
import { fieldWords } from "@misty/core/tasks/taskFields";
import { fieldIcons, TaskFieldValue } from "./TaskFieldValue";
import { recurrenceWords } from "@misty/core/tasks/recurrence";
import { ChipRow } from "./TaskDraftChips";
import { TaskRepeatPicker } from "./TaskRepeat";
import {
  statusChoiceChange,
  statusChoiceName,
  statusChoiceValue,
  statusChoices,
} from "@misty/core/tasks/taskColumns";
import {
  taskIsOpen,
  type TeamSetup,
  type SpaceTeam,
  type SpaceTask,
  type TaskChange,
  type TaskLabel,
  type TaskPriority,
} from "@misty/core/tasks/taskTypes";
import type { SpaceProject, TeamCycle } from "@misty/core/tasks/projectTypes";
import { TaskDatePicker, TaskLabelPicker } from "./TaskPickers";
import { PlanPickers } from "./TaskPlanProperties";
import { projectOptions } from "./WorkOptions";

/** Whether the properties stand as chips in a row rather than one under another. */
const AsChips = createContext(false);

/** One property of a task or a project, as what opens its picker. */
export function PropertyButton({
  label,
  field,
  icon,
  value,
  empty,
  tone = "bright",
  disabled,
  ...rest
}: {
  label: string;
  field: string;
  icon: ButtonIcon;
  value: React.ReactNode;
  /** Nothing is set, so the words ask for it. */
  empty?: boolean;
  tone?: "bright" | "waiting" | "failed";
  disabled?: boolean;
} & Omit<React.ComponentProps<typeof Button>, "children" | "icon" | "value">) {
  const chip = useContext(AsChips);
  return (
    <Button
      {...(chip
        ? { variant: "secondary", size: "sm" }
        : { variant: "quiet", justify: "start", fill: true })}
      icon={icon}
      aria-label={label}
      data-task-field={field}
      disabled={disabled}
      {...rest}
    >
      {empty ? (
        <Text size="control" tone="muted">
          {value}
        </Text>
      ) : (
        <Text size="control" weight="medium" tone={tone}>
          {value}
        </Text>
      )}
    </Button>
  );
}

export function statusOptions() {
  return taskStatuses.map((status) => ({
    value: status,
    label: taskStatusName(status),
    icon: <TaskStatusMark status={status} bare />,
  }));
}

export function priorityOptions() {
  return taskPriorities.map((priority) => ({
    value: priority,
    label: taskPriorityName(priority),
    icon: <PriorityMark priority={priority} bare />,
  }));
}

/** The statuses of a task's own team, by their columns' names. */
export function statusChoiceOptions(setup: TeamSetup | undefined) {
  return statusChoices(setup).map((choice) => ({
    value: choice.value,
    label: choice.label,
    icon: <TaskStatusMark status={choice.kind} bare />,
  }));
}

export function assigneeOptions(people: TaskPeople) {
  return [
    { value: "", label: "No one", icon: <TaskPersonFace people={people} size="glyph" /> },
    ...people.members.map((member) => ({
      value: `user:${member.user_id}`,
      label: member.name,
      icon: <TaskPersonFace userId={member.user_id} people={people} size="glyph" />,
    })),
  ];
}

export function PropertyGroup({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <section aria-label={title} className="flex min-w-0 flex-col">
      <SectionHeading title={title} />
      {children}
    </section>
  );
}

/** What can be set on a task, in groups: how it stands, then its labels and its team. */
export function TaskProperties({
  spaceId,
  task,
  teams,
  setups,
  people,
  labels,
  projects,
  cycles,
  onChange,
  onMove,
  onLabelMade,
  chips = false,
}: {
  spaceId: string;
  task: SpaceTask;
  teams: SpaceTeam[];
  setups: readonly TeamSetup[];
  people: TaskPeople;
  labels: TaskLabel[];
  projects: readonly SpaceProject[];
  cycles: readonly TeamCycle[];
  onChange(change: TaskChange): void;
  onMove(teamId: string): void;
  onLabelMade(): void;
  /** In a row under the title, where there is no column for them. */
  chips?: boolean;
}) {
  const setup = setups.find((item) => item.team_id === task.team_id);
  const team = teams.find((item) => item.id === task.team_id);
  const taskLabels = task.label_ids
    .map((id) => labels.find((label) => label.id === id))
    .filter((label): label is TaskLabel => Boolean(label));
  const others = teams.filter(
    (item) => !item.archived_at && item.space_id === task.space_id && item.id !== task.team_id,
  );
  const status = (
    <SearchablePicker
      label="Status"
      value={statusChoiceValue(task, setup)}
      options={statusChoiceOptions(setup)}
      searchLabel="Change status…"
      emptyLabel="No status matches"
      onPick={(value) => onChange(statusChoiceChange(value))}
      trigger={
        <PropertyButton
          label="Status"
          field="status"
          icon={<TaskStatusMark status={task.status} bare />}
          value={statusChoiceName(task, setup)}
        />
      }
    />
  );
  const priority = (
    <SearchablePicker
      label="Priority"
      value={task.priority}
      options={priorityOptions()}
      searchLabel="Change priority…"
      emptyLabel="No priority matches"
      onPick={(priority) => onChange({ priority: priority as TaskPriority })}
      trigger={
        <PropertyButton
          label="Priority"
          field="priority"
          icon={<PriorityMark priority={task.priority} bare />}
          empty={task.priority === "none"}
          value={task.priority === "none" ? "Set priority" : taskPriorityName(task.priority)}
        />
      }
    />
  );
  const assignee = (
    <SearchablePicker
      label="Assignee"
      value={assigneeValue(task)}
      options={assigneeOptions(people)}
      searchLabel="Assign to…"
      emptyLabel="Nobody matches"
      onPick={(value) => onChange(assigneeChange(value))}
      trigger={
        <PropertyButton
          label="Assignee"
          field="assignee"
          icon={<TaskPersonFace userId={task.assignee_user_id} people={people} size="glyph" />}
          empty={!task.assignee_user_id}
          value={assigneeName(task, people) || "Assign"}
        />
      }
    />
  );
  const labelPicker = (
    <TaskLabelPicker
      spaceId={spaceId}
      labels={labels}
      picked={task.label_ids}
      onCreated={onLabelMade}
      onToggle={(id, on) =>
        onChange({
          label_ids: on ? [...task.label_ids, id] : task.label_ids.filter((item) => item !== id),
        })
      }
      trigger={
        taskLabels.length ? (
          <Button
            variant="quiet"
            justify="start"
            aria-label="Labels"
            data-task-field="labels"
            fill={!chips}
            className="h-auto"
          >
            <span className="flex min-w-0 flex-wrap gap-1 py-1">
              {taskLabels.map((label) => (
                <Badge
                  key={label.id}
                  tone={tagToneItem(label.tone)}
                  variant={tagToneItem(label.tone) ? "default" : "secondary"}
                >
                  {label.name}
                </Badge>
              ))}
            </span>
          </Button>
        ) : (
          <PropertyButton label="Labels" field="labels" icon={Tag} empty value="Add label" />
        )
      }
    />
  );
  const start = (
    <TaskDatePicker
      label="Start date"
      placeholder="Set start date…"
      value={task.start_on ?? ""}
      max={task.due_on}
      marked={task.due_on ? [task.due_on] : []}
      footer={task.due_on ? `Due ${plainDay(task.due_on)}` : undefined}
      onChange={(day) => onChange({ start_on: day })}
      trigger={
        <PropertyButton
          label="Start date"
          field="start"
          icon={CalendarRange}
          empty={!task.start_on}
          value={task.start_on ? `Starts ${plainDay(task.start_on)}` : "Set start date"}
        />
      }
    />
  );
  const due = task.due_on ? dueState(task.due_on, !taskIsOpen(task)) : undefined;
  const duePicker = (
    <TaskDatePicker
      label="Due date"
      placeholder="Set due date…"
      value={task.due_on ?? ""}
      min={task.start_on}
      marked={task.start_on ? [task.start_on] : []}
      footer={task.start_on ? `Starts ${plainDay(task.start_on)}` : undefined}
      onChange={(day) => onChange({ due_on: day })}
      trigger={
        <PropertyButton
          label="Due date"
          field="due"
          icon={CalendarDays}
          empty={!task.due_on}
          tone={due === "overdue" ? "failed" : due === "soon" ? "waiting" : undefined}
          value={task.due_on ? dueWords(task.due_on, !taskIsOpen(task)) : "Set due date"}
        />
      }
    />
  );
  const repeats = (
    <TaskRepeatPicker
      value={task.recurrence}
      onChange={(recurrence) => onChange({ recurrence })}
      trigger={
        <PropertyButton
          label="Repeats"
          field="repeat"
          icon={Repeat}
          empty={!task.recurrence}
          value={task.recurrence ? recurrenceWords(task.recurrence) : "Repeat"}
        />
      }
    />
  );
  const own = (setup?.fields ?? []).map((field) => {
    const value = task.fields[field.id];
    const words = fieldWords(field, value);
    return (
      <TaskFieldValue
        key={field.id}
        field={field}
        value={value}
        onChange={(next) => onChange({ fields: { [field.id]: next } })}
        trigger={
          <PropertyButton
            label={field.name}
            field={`field-${field.id}`}
            icon={fieldIcons[field.kind]}
            empty={!words}
            value={words || field.name}
          />
        }
      />
    );
  });
  const teamPicker = (
    <SearchablePicker
      label="Team"
      value={task.team_id}
      options={[team, ...others]
        .filter((item): item is SpaceTeam => Boolean(item))
        .map((item) => ({ value: item.id, label: item.name, keywords: [item.key] }))}
      searchLabel="Move to team…"
      emptyLabel="No team matches"
      onPick={(teamId) => {
        if (teamId !== task.team_id) onMove(teamId);
      }}
      trigger={
        <PropertyButton
          label="Team"
          field="team"
          icon={teamIcon(setups, task.team_id)}
          value={team?.name ?? "No team"}
          disabled={!others.length}
        />
      }
    />
  );
  const plan = (only?: React.ComponentProps<typeof PlanPickers>["only"]) => (
    <PlanPickers
      task={task}
      setup={setup}
      projects={projects}
      cycles={cycles}
      onChange={onChange}
      only={only}
      button={(fact) => <PropertyButton {...fact} />}
    />
  );
  const planned =
    projectOptions(projects, task.team_id, task.project_id).length > 1 ? (
      <PropertyGroup title="Project">{plan(["project", "milestone"])}</PropertyGroup>
    ) : null;
  if (chips)
    return (
      <AsChips.Provider value>
        <ChipRow>
          {status}
          {priority}
          {assignee}
          {labelPicker}
          {teamPicker}
          {plan()}
          {duePicker}
          {start}
          {repeats}
          {own}
        </ChipRow>
      </AsChips.Provider>
    );
  return (
    <div role="group" aria-label="Properties" className="flex min-w-0 flex-col gap-3">
      <PropertyGroup title="Properties">
        {status}
        {priority}
        {assignee}
        {plan(["estimate", "cycle"])}
        {duePicker}
        {start}
        {repeats}
        {own}
      </PropertyGroup>
      <PropertyGroup title="Labels">{labelPicker}</PropertyGroup>
      {planned}
      <PropertyGroup title="Team">{teamPicker}</PropertyGroup>
    </div>
  );
}
