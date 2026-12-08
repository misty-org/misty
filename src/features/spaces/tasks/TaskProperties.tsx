import { CalendarDays, CalendarRange, Repeat, Tag } from "lucide-react";
import {
  Button,
  PriorityMark,
  PropertyList,
  SearchablePicker,
  TagDots,
  TaskStatusMark,
  spaceIcons,
  taskPriorities,
  taskPriorityName,
  taskStatuses,
  taskStatusName,
} from "@misty/ui";
import { assigneeName, PersonOrAgentFace, type TaskPeople } from "./TaskFace";
import { assigneeChange, assigneeValue } from "./TaskMenus";
import { dueWords, plainDay } from "./task_dates";
import { fieldIcons, fieldWords, TaskFieldValue } from "./TaskFieldValue";
import { recurrenceWords, TaskRepeatPicker } from "./TaskRepeat";
import {
  statusChoiceChange,
  statusChoiceName,
  statusChoiceValue,
  statusChoices,
} from "./task_columns";
import {
  taskIsOpen,
  type ProjectSetup,
  type SpaceProject,
  type SpaceTask,
  type TaskChange,
  type TaskLabel,
  type TaskPriority,
} from "./task_types";
import { TaskDatePicker, TaskLabelPicker } from "./TaskPickers";

const ProjectIcon = spaceIcons.projects;

function PropertyButton({
  label,
  field,
  icon,
  value,
  disabled,
  chip,
  ...rest
}: {
  label: string;
  field: string;
  icon?: React.ReactElement;
  value: React.ReactNode;
  disabled?: boolean;
  chip?: boolean;
} & Omit<React.ComponentProps<typeof Button>, "children" | "icon" | "value">) {
  return (
    <Button
      variant={chip ? "secondary" : "quiet"}
      size="sm"
      justify="start"
      icon={icon}
      aria-label={label}
      data-task-field={field}
      disabled={disabled}
      {...rest}
    >
      {value}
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

export function seesProject(
  setup: ProjectSetup | undefined,
  member: { user_id: string; role: string },
) {
  return Boolean(member.user_id) || Boolean(setup);
}

export function assigneeOptions(people: TaskPeople, setup?: ProjectSetup) {
  return [
    { value: "", label: "No one", icon: <PersonOrAgentFace people={people} size="glyph" /> },
    ...people.members
      .filter((member) => seesProject(setup, member))
      .map((member) => ({
        value: `user:${member.user_id}`,
        label: member.name,
        icon: <PersonOrAgentFace userId={member.user_id} people={people} size="glyph" />,
      })),
    ...people.agents.map((agent) => ({
      value: `agent:${agent.id}`,
      label: agent.name,
      icon: <PersonOrAgentFace agentId={agent.id} people={people} size="glyph" />,
    })),
  ];
}

type TaskPropertyArgs = {
  spaceId: string;
  task: SpaceTask;
  projects: SpaceProject[];
  setup: ProjectSetup | undefined;
  people: TaskPeople;
  labels: TaskLabel[];
  onChange(change: TaskChange): void;
  onMove(projectId: string): void;
  onLabelMade(): void;
};

const chipLabels = ["Status", "Priority", "Assignee", "Due date"];

function propertyItems(
  {
    spaceId,
    task,
    projects,
    setup,
    people,
    labels,
    onChange,
    onMove,
    onLabelMade,
  }: TaskPropertyArgs,
  chip: boolean,
): React.ComponentProps<typeof PropertyList>["items"] {
  const project = projects.find((item) => item.id === task.project_id);
  const taskLabels = task.label_ids
    .map((id) => labels.find((label) => label.id === id))
    .filter((label): label is TaskLabel => Boolean(label));
  const others = projects.filter((item) => !item.archived_at && item.id !== task.project_id);
  return [
        {
          label: "Status",
          value: (
            <SearchablePicker
              label="Status"
              value={statusChoiceValue(task, setup)}
              options={statusChoices(setup).map((choice) => ({
                value: choice.value,
                label: choice.label,
                icon: <TaskStatusMark status={choice.kind} bare />,
              }))}
              searchLabel="Change status…"
              emptyLabel="No status matches"
              onPick={(value) => onChange(statusChoiceChange(value))}
              trigger={
                <PropertyButton
                  label="Status"
                  field="status"
                  chip={chip}
                  icon={<TaskStatusMark status={task.status} bare />}
                  value={statusChoiceName(task, setup)}
                />
              }
            />
          ),
        },
        {
          label: "Priority",
          value: (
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
                  chip={chip}
                  icon={<PriorityMark priority={task.priority} bare />}
                  value={taskPriorityName(task.priority)}
                />
              }
            />
          ),
        },
        {
          label: "Assignee",
          value: (
            <SearchablePicker
              label="Assignee"
              value={assigneeValue(task)}
              options={assigneeOptions(people, setup)}
              searchLabel="Assign to…"
              emptyLabel="Nobody matches"
              onPick={(value) => onChange(assigneeChange(value))}
              trigger={
                <PropertyButton
                  label="Assignee"
                  field="assignee"
                  chip={chip}
                  icon={
                    <PersonOrAgentFace
                      userId={task.assignee_user_id}
                      agentId={task.assignee_agent_id}
                      people={people}
                      size="glyph"
                    />
                  }
                  value={assigneeName(task, people) || "Unassigned"}
                />
              }
            />
          ),
        },
        {
          label: "Labels",
          value: (
            <TaskLabelPicker
              spaceId={spaceId}
              labels={labels}
              picked={task.label_ids}
              onCreated={onLabelMade}
              onToggle={(id, on) =>
                onChange({
                  label_ids: on
                    ? [...task.label_ids, id]
                    : task.label_ids.filter((item) => item !== id),
                })
              }
              trigger={
                <PropertyButton
                  label="Labels"
                  field="labels"
                  icon={
                    taskLabels.length ? (
                      <TagDots
                        tags={taskLabels.map((label) => ({ name: label.name, color: label.tone }))}
                      />
                    ) : (
                      <Tag />
                    )
                  }
                  value={taskLabels.map((label) => label.name).join(", ") || "Add labels"}
                />
              }
            />
          ),
        },
        {
          label: "Start date",
          value: (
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
                  icon={<CalendarRange />}
                  value={task.start_on ? plainDay(task.start_on) : "Set start date"}
                />
              }
            />
          ),
        },
        {
          label: "Due date",
          value: (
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
                  chip={chip}
                  icon={<CalendarDays />}
                  value={task.due_on ? dueWords(task.due_on, !taskIsOpen(task)) : "Set due date"}
                />
              }
            />
          ),
        },
        {
          label: "Repeats",
          value: (
            <TaskRepeatPicker
              value={task.recurrence}
              onChange={(recurrence) => onChange({ recurrence })}
              trigger={
                <PropertyButton
                  label="Repeats"
                  field="repeat"
                  icon={<Repeat />}
                  value={recurrenceWords(task.recurrence)}
                />
              }
            />
          ),
        },
        ...(setup?.fields ?? []).map((field) => {
          const Icon = fieldIcons[field.kind];
          const value = task.fields[field.id];
          return {
            id: field.id,
            label: field.name,
            value: (
              <TaskFieldValue
                field={field}
                value={value}
                onChange={(next) => onChange({ fields: { [field.id]: next } })}
                trigger={
                  <PropertyButton
                    label={field.name}
                    field={`field-${field.id}`}
                    icon={<Icon />}
                    value={fieldWords(field, value) || "Empty"}
                  />
                }
              />
            ),
          };
        }),
        {
          label: "Project",
          value: (
            <SearchablePicker
              label="Project"
              value={task.project_id}
              options={[project, ...others]
                .filter((item): item is SpaceProject => Boolean(item))
                .map((item) => ({ value: item.id, label: item.name, keywords: [item.key] }))}
              searchLabel="Move to project…"
              emptyLabel="No project matches"
              onPick={(projectId) => {
                if (projectId !== task.project_id) onMove(projectId);
              }}
              trigger={
                <PropertyButton
                  label="Project"
                  field="project"
                  icon={<ProjectIcon />}
                  value={project?.name ?? "No project"}
                  disabled={!others.length}
                />
              }
            />
          ),
        },
  ];
}

export function TaskProperties({
  layout = "rail",
  ...args
}: TaskPropertyArgs & { layout?: "side" | "stacked" | "rail" }) {
  return <PropertyList label="Properties" layout={layout} items={propertyItems(args, false)} />;
}

export function TaskChips(args: TaskPropertyArgs) {
  return (
    <div role="group" aria-label="Properties" className="grid grid-cols-2 gap-2">
      {propertyItems(args, true)
        .filter((item) => chipLabels.includes(item.label))
        .map((item) => (
          <div key={item.label} className="flex min-w-0 [&>*]:w-full [&>*]:min-w-0">
            {item.value}
          </div>
        ))}
    </div>
  );
}

export function TaskDetails(args: TaskPropertyArgs) {
  return (
    <PropertyList
      label="Details"
      layout="grouped"
      items={propertyItems(args, true).filter((item) => !chipLabels.includes(item.label))}
    />
  );
}
