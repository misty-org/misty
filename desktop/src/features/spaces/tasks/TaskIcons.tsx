import {
  CalendarClock,
  CalendarDays,
  CalendarPlus,
  CalendarRange,
  CircleUserRound,
  Box,
  Diamond,
  FolderKanban,
  GitCompareArrows,
  History,
  RefreshCw,
  Triangle,
  SignalHigh,
  Tag,
  UserRoundPen,
} from "lucide-react";
import {
  MenuIconSlot,
  PriorityMark,
  TagDot,
  TaskStatusMark,
  type MenuIcon,
} from "@misty-ui/desktop";
import { subjectField } from "@misty/core/tasks/taskView";
import type { BaseSubject, FilterSubject } from "@misty/core/tasks/taskView";
import type { FilterOption } from "@misty/core/tasks/taskFilters";
import type { TaskGroup } from "@misty/core/tasks/taskGroups";
import type { TeamField, TeamSetup } from "@misty/core/tasks/taskTypes";
import type { SpaceProject } from "@misty/core/tasks/projectTypes";
import { ProjectMark, TeamMark } from "./ToneIcon";
import { fieldIcons } from "./TaskFieldValue";
import { TaskPersonFace, type TaskPeople } from "./TaskFace";

const subjectIcons: Record<BaseSubject, MenuIcon> = {
  status: <TaskStatusMark status="in_progress" bare />,
  assignee: CircleUserRound,
  priority: SignalHigh,
  labels: Tag,
  team: FolderKanban,
  due: CalendarDays,
  start: CalendarRange,
  creator: UserRoundPen,
  created: CalendarPlus,
  updated: History,
  project: Box,
  milestone: Diamond,
  cycle: RefreshCw,
  estimate: Triangle,
  relation: GitCompareArrows,
};

export function subjectIcon(subject: FilterSubject, fields: readonly TeamField[]): MenuIcon {
  const fieldId = subjectField(subject);
  if (!fieldId) return subjectIcons[subject as BaseSubject];
  const kind = fields.find((field) => field.id === fieldId)?.kind;
  return kind ? fieldIcons[kind] : CalendarClock;
}

/** What a choice is drawn as, where that says more than its name. */
export function optionIcon(
  option: Pick<
    FilterOption,
    "label" | "status" | "priority" | "labelTone" | "userId" | "teamId" | "projectId"
  >,
  people: TaskPeople,
  setups: readonly TeamSetup[],
  projects: readonly Pick<SpaceProject, "id" | "icon" | "tone">[] = [],
): MenuIcon | undefined {
  if (option.status) return <TaskStatusMark status={option.status} bare />;
  if (option.priority) return <PriorityMark priority={option.priority} bare />;
  if (option.labelTone !== undefined)
    return <TagDot color={option.labelTone} label={option.label} />;
  if (option.userId !== undefined)
    return <TaskPersonFace userId={option.userId || undefined} people={people} size="glyph" />;
  if (option.teamId) return <TeamMark setups={setups} teamId={option.teamId} />;
  if (option.projectId)
    return <ProjectMark project={projects.find((item) => item.id === option.projectId)} />;
  return undefined;
}

/** What a group's heading starts with. */
export function groupMark(
  group: TaskGroup,
  people: TaskPeople,
  setups: readonly TeamSetup[],
  projects: readonly Pick<SpaceProject, "id" | "icon" | "tone">[] = [],
): React.ReactElement | undefined {
  const icon = optionIcon(
    { ...group, label: group.title, status: group.kind },
    people,
    setups,
    projects,
  );
  return icon && <MenuIconSlot icon={icon} />;
}
