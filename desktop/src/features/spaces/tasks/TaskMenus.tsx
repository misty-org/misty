import {
  AlarmClock,
  Archive,
  ArchiveRestore,
  ArrowRightLeft,
  Bell,
  BellOff,
  Bot,
  Box,
  CalendarClock,
  CalendarDays,
  Copy,
  CopyPlus,
  Diamond,
  FileText,
  GitBranch,
  Hash,
  Link2,
  Play,
  RefreshCw,
  SquareTerminal,
  Star,
  StarOff,
  Tag,
  Trash2,
  Triangle,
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
  dayLabel,
} from "@misty/ui";
import { TaskPersonFace, type TaskPeople } from "./TaskFace";
import { cycleOptions, estimateOptions, milestoneOptions, projectOptions } from "./WorkOptions";
import {
  statusChoiceChange,
  statusChoiceValue,
  statusChoices,
} from "@misty/work/tasks/task_columns";
import type { SpaceProject, TeamCycle } from "@misty/work/tasks/project_types";
import { laterChoices } from "@misty/work/tasks/inbox_words";
import { taskBranch, taskLink, taskMarkdown } from "@misty/work/tasks/task_copy";
import { dueChoices } from "@misty/work/tasks/task_moves";
import { taskPrompt } from "@misty/work/tasks/task_prompt";
import type {
  TeamSetup,
  SpaceTeam,
  SpaceTask,
  TaskChange,
  TaskLabel,
  TaskPriority,
  TaskStatus,
} from "@misty/work/tasks/task_types";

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

export function assigneeValue(task: Pick<SpaceTask, "assignee_user_id">) {
  if (task.assignee_user_id) return `user:${task.assignee_user_id}`;
  return "";
}

export function assigneeChange(value: string): TaskChange {
  return { assignee_user_id: value.startsWith("user:") ? value.slice(5) : "" };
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
          icon={<TaskPersonFace userId={member.user_id} people={people} size="glyph" />}
          label={member.name}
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

/** When something put off comes back. */
export function LaterMenuItems({ onPick }: { onPick(until: Date, words: string): void }) {
  return laterChoices().map(({ label, at, words }) => (
    <MenuItem key={label} label={label} onSelect={() => onPick(at, words)} />
  ));
}

/** The project, the milestone, the cycle and the size a task can be given, where it can have them. */
function PlanMenus({
  task,
  setup,
  projects,
  cycles,
  onChange,
}: {
  task: SpaceTask;
  setup?: TeamSetup;
  projects: readonly SpaceProject[];
  cycles: readonly TeamCycle[];
  onChange(change: TaskChange): void;
}) {
  const project = projects.find((item) => item.id === task.project_id);
  const menus = [
    {
      label: "Project",
      icon: Box,
      options: projectOptions(projects, task.team_id, task.project_id),
      value: task.project_id,
      change: (project_id: string) => ({ project_id }),
    },
    {
      label: "Milestone",
      icon: Diamond,
      options: milestoneOptions(project),
      value: task.milestone_id,
      change: (milestone_id: string) => ({ milestone_id }),
    },
    {
      label: "Cycle",
      icon: RefreshCw,
      options: cycleOptions(cycles, task.team_id, task.cycle_id),
      value: task.cycle_id,
      change: (cycle_id: string) => ({ cycle_id }),
    },
    {
      label: "Estimate",
      icon: Triangle,
      options: estimateOptions(setup?.estimates ?? ""),
      value: task.estimate ? String(task.estimate) : "",
      change: (value: string) => ({ estimate: value ? Number(value) : null }),
    },
  ];
  // Each starts with "none", which on its own is nothing to pick from.
  return menus
    .filter(({ options }) => options.length > 1)
    .map(({ label, icon, options, value, change }) => (
      <MenuSubmenu key={label} icon={icon} label={label}>
        <MenuRadioGroup value={value ?? ""} onValueChange={(next) => onChange(change(next))}>
          {options.map((option) => (
            <MenuRadioItem
              key={option.value}
              value={option.value}
              icon={option.icon}
              label={option.label}
            />
          ))}
        </MenuRadioGroup>
      </MenuSubmenu>
    ));
}

/** What can be done with a task apart from changing it. Left out, its row isn't there. */
export interface TaskMenuActions {
  onChange(change: TaskChange): void;
  onCopy(text: string, what: string): void;
  onArchive(): void;
  onDelete(): void;
  onDuplicate?(): void;
  onRemind?(until: Date, words: string): void;
  /** Whether the person hears about it, and has it among their favorites. */
  followed?: boolean;
  onFollow?(followed: boolean): void;
  starred?: boolean;
  onStar?(): void;
  onMove?(teamId: string): void;
  onRun?(): void;
  onPlan?(): void;
  workspace?: { attached: boolean; onClick(): void };
}

export function TaskMenuItems({
  task,
  people,
  labels,
  setup,
  teams,
  onChange,
  onCopy,
  onArchive,
  onDelete,
  onDuplicate,
  onRemind,
  followed,
  onFollow,
  starred,
  onStar,
  onMove,
  onRun,
  onPlan,
  workspace,
  projects = [],
  cycles = [],
}: TaskMenuActions & {
  task: SpaceTask;
  people: TaskPeople;
  labels: TaskLabel[];
  setup?: TeamSetup;
  teams: readonly SpaceTeam[];
  projects?: readonly SpaceProject[];
  cycles?: readonly TeamCycle[];
}) {
  const team = teams.find((item) => item.id === task.team_id);
  const others = teams.filter(
    (item) => !item.archived_at && item.space_id === task.space_id && item.id !== task.team_id,
  );
  return (
    <>
      <MenuSubmenu icon={<TaskStatusMark status={task.status} bare />} label="Status">
        <MenuRadioGroup
          value={statusChoiceValue(task, setup)}
          onValueChange={(value) => onChange(statusChoiceChange(value))}
        >
          {statusChoices(setup).map((choice) => (
            <MenuRadioItem
              key={choice.value}
              value={choice.value}
              icon={<TaskStatusMark status={choice.kind} bare />}
              label={choice.label}
            />
          ))}
        </MenuRadioGroup>
      </MenuSubmenu>
      <MenuSubmenu icon={<PriorityMark priority={task.priority} bare />} label="Priority">
        <PriorityMenuItems value={task.priority} onPick={(priority) => onChange({ priority })} />
      </MenuSubmenu>
      <MenuSubmenu
        icon={<TaskPersonFace userId={task.assignee_user_id} people={people} size="glyph" />}
        label="Assignee"
      >
        <AssigneeMenuItems
          value={assigneeValue(task)}
          people={people}
          onPick={(value) => onChange(assigneeChange(value))}
        />
      </MenuSubmenu>
      {labels.length ? (
        <MenuSubmenu icon={Tag} label="Labels">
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
      <PlanMenus
        task={task}
        setup={setup}
        projects={projects}
        cycles={cycles}
        onChange={onChange}
      />
      {onMove && others.length ? (
        <MenuSubmenu icon={ArrowRightLeft} label="Move to team">
          {others.map((item) => (
            <MenuItem key={item.id} label={item.name} onSelect={() => onMove(item.id)} />
          ))}
        </MenuSubmenu>
      ) : null}
      {onRun || onPlan || workspace ? <MenuSeparator /> : null}
      {onRun ? <MenuItem icon={Play} label="Run in Work" onSelect={onRun} /> : null}
      {workspace ? (
        <MenuItem
          icon={SquareTerminal}
          label={workspace.attached ? "Open workspace" : "Start workspace"}
          onSelect={workspace.onClick}
        />
      ) : null}
      {onPlan ? <MenuItem icon={CalendarClock} label="Plan time" onSelect={onPlan} /> : null}
      {onRemind || onFollow || onStar ? <MenuSeparator /> : null}
      {onRemind ? (
        <MenuSubmenu icon={AlarmClock} label="Remind me">
          <LaterMenuItems onPick={onRemind} />
        </MenuSubmenu>
      ) : null}
      {onFollow ? (
        <MenuItem
          icon={followed ? BellOff : Bell}
          label={followed ? "Unsubscribe" : "Subscribe"}
          shortcut="⇧S"
          onSelect={() => onFollow(!followed)}
        />
      ) : null}
      {onStar ? (
        <MenuItem
          icon={starred ? StarOff : Star}
          label={starred ? "Remove from favorites" : "Add to favorites"}
          onSelect={onStar}
        />
      ) : null}
      <MenuSeparator />
      <MenuSubmenu icon={Copy} label="Copy">
        <MenuItem
          icon={Link2}
          label="Link"
          shortcut="⌘⇧,"
          onSelect={() => onCopy(taskLink(task), "Link")}
        />
        <MenuItem icon={Hash} label="Key" shortcut="⌘." onSelect={() => onCopy(task.key, "Key")} />
        <MenuItem
          icon={Type}
          label="Title"
          shortcut="⌘⇧'"
          onSelect={() => onCopy(task.title, "Title")}
        />
        <MenuItem
          icon={GitBranch}
          label="Branch name"
          shortcut="⌘⇧."
          onSelect={() => onCopy(taskBranch(task), "Branch name")}
        />
        <MenuItem
          icon={FileText}
          label="Markdown"
          shortcut="⌘⌥C"
          onSelect={() => onCopy(taskMarkdown(task), "Markdown")}
        />
        <MenuItem
          icon={Bot}
          label="Prompt for an agent"
          shortcut="⌘⌥P"
          onSelect={() => onCopy(taskPrompt(task, team), "Prompt")}
        />
      </MenuSubmenu>
      {onDuplicate ? <MenuItem icon={CopyPlus} label="Duplicate" onSelect={onDuplicate} /> : null}
      {task.can_manage ? (
        <>
          <MenuSeparator />
          <MenuItem
            icon={task.archived_at ? ArchiveRestore : Archive}
            label={task.archived_at ? "Restore" : "Archive"}
            onSelect={onArchive}
          />
          <MenuItem icon={Trash2} label="Delete" shortcut="⌘⌫" danger onSelect={onDelete} />
        </>
      ) : null}
    </>
  );
}
