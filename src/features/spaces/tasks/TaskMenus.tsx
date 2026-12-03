import {
  Archive,
  ArrowRightLeft,
  CalendarDays,
  Copy,
  CopyPlus,
  FileText,
  GitBranch,
  Link2,
  SquircleDashed,
  Trash2,
  Type,
} from "lucide-react";
import {
  MenuCheckItem,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuSubmenu,
  PriorityMark,
  TagDot,
  TaskStatusMark,
  UnassignedFace,
  taskPriorities,
  taskPriorityName,
  taskStatuses,
  taskStatusName,
  addDays,
  dayLabel,
  dayString,
  weekStartOf,
} from "@misty/ui";
import { PersonOrAgentFace, type TaskPeople } from "./TaskFace";
import type {
  SpaceProject,
  SpaceTask,
  TaskChange,
  TaskLabel,
  TaskPriority,
  TaskStatus,
} from "./task_types";

export function StatusMenuItems({
  value,
  onPick,
}: {
  value: TaskStatus;
  onPick(status: TaskStatus): void;
}) {
  return (
    <MenuRadioGroup value={value} onValueChange={(next) => onPick(next as TaskStatus)}>
      {taskStatuses.map((status) => (
        <MenuRadioItem
          key={status}
          value={status}
          icon={<TaskStatusMark status={status} bare />}
          label={taskStatusName(status)}
        />
      ))}
    </MenuRadioGroup>
  );
}

export function PriorityMenuItems({
  value,
  onPick,
}: {
  value: TaskPriority;
  onPick(priority: TaskPriority): void;
}) {
  return (
    <MenuRadioGroup value={value} onValueChange={(next) => onPick(next as TaskPriority)}>
      {taskPriorities.map((priority) => (
        <MenuRadioItem
          key={priority}
          value={priority}
          icon={<PriorityMark priority={priority} bare />}
          label={taskPriorityName(priority)}
        />
      ))}
    </MenuRadioGroup>
  );
}

export function assigneeValue(task: Pick<SpaceTask, "assignee_user_id" | "assignee_agent_id">) {
  if (task.assignee_agent_id) return `agent:${task.assignee_agent_id}`;
  if (task.assignee_user_id) return `user:${task.assignee_user_id}`;
  return "";
}

export function assigneeChange(value: string): TaskChange {
  if (value.startsWith("agent:"))
    return { assignee_agent_id: value.slice(6), assignee_user_id: "" };
  if (value.startsWith("user:")) return { assignee_user_id: value.slice(5), assignee_agent_id: "" };
  return { assignee_user_id: "", assignee_agent_id: "" };
}

export function AssigneeMenuItems({
  value,
  people,
  onPick,
}: {
  value: string;
  people: TaskPeople;
  onPick(value: string): void;
}) {
  return (
    <MenuRadioGroup value={value} onValueChange={onPick}>
      <MenuRadioItem value="" icon={<UnassignedFace size="glyph" bare />} label="No one" />
      {people.members.map((member) => (
        <MenuRadioItem
          key={member.user_id}
          value={`user:${member.user_id}`}
          icon={<PersonOrAgentFace userId={member.user_id} people={people} size="glyph" />}
          label={member.name}
        />
      ))}
      {people.agents.map((agent) => (
        <MenuRadioItem
          key={agent.id}
          value={`agent:${agent.id}`}
          icon={<PersonOrAgentFace agentId={agent.id} people={people} size="glyph" />}
          label={agent.name}
        />
      ))}
    </MenuRadioGroup>
  );
}

export function LabelMenuItems({
  labels,
  picked,
  onToggle,
}: {
  labels: TaskLabel[];
  picked: string[];
  onToggle(labelId: string, on: boolean): void;
}) {
  return (
    <>
      {labels.map((label) => (
        <MenuCheckItem
          key={label.id}
          icon={<TagDot color={label.tone} label={label.name} />}
          label={label.name}
          checked={picked.includes(label.id)}
          onCheckedChange={(on) => onToggle(label.id, on)}
          closeOnSelect={false}
        />
      ))}
    </>
  );
}

export function branchName(task: SpaceTask) {
  const words = task.title
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .split("-")
    .slice(0, 6)
    .join("-");
  return `${task.key.toLowerCase()}-${words}`.replace(/-+$/, "");
}

export function dueChoices() {
  const today = new Date();
  const day = today.getDay();
  const choices = [
    { label: "Today", day: dayString(today) },
    { label: "Tomorrow", day: dayString(addDays(today, 1)) },
    {
      label: "This weekend",
      day: dayString(day === 0 || day === 6 ? today : addDays(today, 6 - day)),
    },
    { label: "Next week", day: dayString(addDays(weekStartOf(today, 1), 7)) },
  ];
  return choices.filter(
    (item, index) => choices.findIndex((other) => other.day === item.day) === index,
  );
}

export function DueMenuItems({
  value,
  start,
  onPick,
}: {
  value?: string;
  start?: string;
  onPick(day: string): void;
}) {
  return (
    <MenuRadioGroup value={value ?? ""} onValueChange={onPick}>
      {dueChoices()
        .filter((choice) => !start || choice.day >= start)
        .map((choice) => (
          <MenuRadioItem
            key={choice.label}
            value={choice.day}
            label={`${choice.label}, ${dayLabel(choice.day)}`}
          />
        ))}
      {value ? <MenuRadioItem value="" label="No due date" /> : null}
    </MenuRadioGroup>
  );
}

export function taskMarkdown(task: SpaceTask) {
  const body = task.description.trim();
  return body ? `# ${task.key} ${task.title}\n\n${body}` : `# ${task.key} ${task.title}`;
}

export function TaskMenuItems({
  task,
  people,
  labels,
  projects = [],
  onChange,
  onCopy,
  onArchive,
  onDelete,
  onDuplicate,
  onMove,
  link,
}: {
  link?: string;
  task: SpaceTask;
  people: TaskPeople;
  labels: TaskLabel[];
  projects?: SpaceProject[];
  onChange(change: TaskChange): void;
  onCopy(text: string, what: string): void;
  onArchive(): void;
  onDelete(): void;
  onDuplicate?(): void;
  onMove?(projectId: string): void;
}) {
  const others = projects.filter((item) => !item.archived_at && item.id !== task.project_id);
  return (
    <>
      <MenuSubmenu icon={<TaskStatusMark status={task.status} bare />} label="Status">
        <StatusMenuItems value={task.status} onPick={(status) => onChange({ status })} />
      </MenuSubmenu>
      <MenuSubmenu icon={<PriorityMark priority={task.priority} bare />} label="Priority">
        <PriorityMenuItems value={task.priority} onPick={(priority) => onChange({ priority })} />
      </MenuSubmenu>
      <MenuSubmenu
        icon={
          <PersonOrAgentFace
            userId={task.assignee_user_id}
            agentId={task.assignee_agent_id}
            people={people}
            size="glyph"
          />
        }
        label="Assignee"
      >
        <AssigneeMenuItems
          value={assigneeValue(task)}
          people={people}
          onPick={(value) => onChange(assigneeChange(value))}
        />
      </MenuSubmenu>
      {labels.length ? (
        <MenuSubmenu label="Labels">
          <LabelMenuItems
            labels={labels}
            picked={task.label_ids}
            onToggle={(id, on) =>
              onChange({
                label_ids: on
                  ? [...task.label_ids, id]
                  : task.label_ids.filter((item) => item !== id),
              })
            }
          />
        </MenuSubmenu>
      ) : null}
      <MenuSubmenu icon={CalendarDays} label="Due date">
        <DueMenuItems
          value={task.due_on}
          start={task.start_on}
          onPick={(due_on) => onChange({ due_on })}
        />
      </MenuSubmenu>
      <MenuSeparator />
      {link ? (
        <MenuItem
          icon={Link2}
          label="Copy link"
          shortcut="⌘⇧,"
          onSelect={() => onCopy(link, "Link")}
        />
      ) : null}
      <MenuItem
        icon={Copy}
        label="Copy key"
        shortcut="⌘."
        onSelect={() => onCopy(task.key, "Key")}
      />
      <MenuItem
        icon={Type}
        label="Copy title"
        shortcut="⌘⇧'"
        onSelect={() => onCopy(task.title, "Title")}
      />
      <MenuItem
        icon={GitBranch}
        label="Copy branch name"
        shortcut="⌘⇧."
        onSelect={() => onCopy(branchName(task), "Branch name")}
      />
      <MenuItem
        icon={FileText}
        label="Copy as Markdown"
        shortcut="⌘⌥C"
        onSelect={() => onCopy(taskMarkdown(task), "Markdown")}
      />
      {task.pull_requests[0] ? (
        <MenuItem
          icon={Link2}
          label={`Copy pull request #${task.pull_requests[0].number}`}
          onSelect={() => onCopy(task.pull_requests[0].url, "Link")}
        />
      ) : null}
      <MenuSeparator />
      {onDuplicate ? <MenuItem icon={CopyPlus} label="Duplicate" onSelect={onDuplicate} /> : null}
      {onMove && others.length ? (
        <MenuSubmenu icon={ArrowRightLeft} label="Move to project">
          {others.map((item) => (
            <MenuItem key={item.id} label={item.name} onSelect={() => onMove(item.id)} />
          ))}
        </MenuSubmenu>
      ) : null}
      {task.status !== "backlog" ? (
        <MenuItem
          icon={SquircleDashed}
          label="Move to backlog"
          onSelect={() => onChange({ status: "backlog" })}
        />
      ) : null}
      {task.can_manage ? (
        <>
          <MenuSeparator />
          <MenuItem icon={Archive} label="Archive" onSelect={onArchive} />
          <MenuItem icon={Trash2} label="Delete" shortcut="⌘⌫" danger onSelect={onDelete} />
        </>
      ) : null}
    </>
  );
}
