import type { TaskActivity, TaskPriority, TaskStatus } from "@misty/work/tasks/taskTypes";
import { Icon, PriorityMark, TaskStatusMark } from "@misty-ui/mobile";
import {
  Archive,
  Box,
  CalendarDays,
  CalendarRange,
  CircleDot,
  Columns3,
  CornerDownRight,
  Diamond,
  Flag,
  FolderKanban,
  GitPullRequest,
  IterationCcw,
  Link2,
  Paperclip,
  Pencil,
  Plus,
  Repeat,
  SlidersHorizontal,
  Tag,
  UserRound,
  type LucideIcon,
} from "lucide-react-native";

const icons: Record<string, LucideIcon> = {
  created: Plus,
  title: Pencil,
  description: Pencil,
  assignee: UserRound,
  labels: Tag,
  start: CalendarRange,
  due: CalendarDays,
  moved: FolderKanban,
  project: Box,
  milestone: Flag,
  cycle: IterationCcw,
  estimate: Diamond,
  archived: Archive,
  restored: Archive,
  column: Columns3,
  field: SlidersHorizontal,
  recurrence: Repeat,
  parent: CornerDownRight,
  relation: Link2,
  link: Link2,
  attachment: Paperclip,
};

/** What a line of a task's activity is about: the status or priority it became, or the icon of the part that changed. */
export function ActivityMark({ entry: { kind, data } }: { entry: TaskActivity }) {
  if (kind === "status" && data.to) return <TaskStatusMark status={data.to as TaskStatus} bare />;
  if (kind === "priority" && data.to)
    return <PriorityMark priority={data.to as TaskPriority} bare />;
  return (
    <Icon
      icon={icons[kind] ?? (kind.startsWith("pr_") ? GitPullRequest : CircleDot)}
      size="detail"
      color="cream-muted"
    />
  );
}
