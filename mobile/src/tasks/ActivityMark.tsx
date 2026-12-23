import { Icon, PriorityMark, TaskStatusMark } from "@misty/ui-native";
import { Archive, CalendarDays, CalendarRange, FolderKanban, Pencil, Plus, Tag, UserRound } from "lucide-react-native";
import type { TaskEventPart } from "@/model/task_types";

const icons = {
  created: Plus,
  title: Pencil,
  description: Pencil,
  assignee: UserRound,
  labels: Tag,
  start: CalendarRange,
  due: CalendarDays,
  project: FolderKanban,
  archived: Archive,
};

/** What a line of a task's activity is about: the status or priority it became, or the icon of the part that changed. */
export function ActivityMark({ part }: { part: TaskEventPart }) {
  if (part.kind === "status") return <TaskStatusMark status={part.to} bare />;
  if (part.kind === "priority") return <PriorityMark priority={part.to} bare />;
  return <Icon icon={icons[part.kind]} size="detail" color="cream-muted" />;
}
