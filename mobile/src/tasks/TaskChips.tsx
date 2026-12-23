import { Icon, PriorityMark, PropertyChip, TagDots, TaskStatusMark, taskPriorityName, taskStatusName } from "@misty/ui-native";
import { CalendarDays, CalendarRange, FolderKanban, Tag } from "lucide-react-native";
import { View } from "react-native";
import { useChats } from "@/model/chat_store";
import { useTasks } from "@/model/task_store";
import type { TaskFields } from "@/model/task_types";
import { TaskFace } from "./TaskFace";
import type { TaskField } from "./TaskFieldSheet";
import { dueTone, dueWords, plainDay } from "./due";

/** What is set on a task, each opening its own choices. */
export function TaskChips({ task, onOpen }: { task: TaskFields; onOpen: (field: TaskField) => void }) {
  const project = useTasks((state) => state.projects.find((item) => item.id === task.projectId));
  const all = useTasks((state) => state.labels);
  const assignee = useChats((state) => state.people.find((person) => person.id === task.assigneeId));
  const labels = all.filter((label) => task.labelIds.includes(label.id));
  const open = task.status !== "done" && task.status !== "canceled";
  const tone = task.dueOn ? dueTone(task.dueOn, open) : "later";
  return (
    <View className="flex-row flex-wrap gap-1.5 px-4">
      <PropertyChip label="Status" value={taskStatusName(task.status)} mark={<TaskStatusMark status={task.status} bare />} onPress={() => onOpen("status")} />
      <PropertyChip
        label="Priority"
        value={task.priority === "none" ? "Priority" : taskPriorityName(task.priority)}
        empty={task.priority === "none"}
        mark={<PriorityMark priority={task.priority} bare />}
        onPress={() => onOpen("priority")}
      />
      <PropertyChip label="Assignee" value={assignee?.name ?? "Assign"} empty={!assignee} mark={<TaskFace personId={task.assigneeId} />} onPress={() => onOpen("assignee")} />
      {task.startOn ? (
        <PropertyChip label="Start date" value={`Starts ${plainDay(task.startOn)}`} mark={<Icon icon={CalendarRange} size="detail" color="cream-muted" />} onPress={() => onOpen("start")} />
      ) : null}
      <PropertyChip
        label="Due date"
        value={task.dueOn ? dueWords(task.dueOn, open) : "Due date"}
        empty={!task.dueOn}
        tone={tone === "overdue" ? "failed" : tone === "soon" ? "waiting" : "default"}
        mark={<Icon icon={CalendarDays} size="detail" color="cream-muted" />}
        onPress={() => onOpen("due")}
      />
      <PropertyChip
        label="Labels"
        value={labels.length ? labels.map((label) => label.name).join(", ") : "Labels"}
        empty={!labels.length}
        mark={labels.length ? <TagDots tags={labels} /> : <Icon icon={Tag} size="detail" color="cream-muted" />}
        onPress={() => onOpen("labels")}
      />
      <PropertyChip label="Project" value={project?.name ?? "Project"} mark={<Icon icon={FolderKanban} size="detail" color="cream-muted" />} onPress={() => onOpen("project")} />
    </View>
  );
}
