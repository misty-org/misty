import { statusChoiceName } from "@misty/work/tasks/task_columns";
import { dueState, dueWords, plainDay } from "@misty/work/tasks/task_dates";
import type { TaskDraft } from "@misty/work/tasks/task_draft";
import { fieldWords, orderedFields } from "@misty/work/tasks/task_fields";
import { recurrenceWords } from "@misty/work/tasks/recurrence";
import { taskIsOpen } from "@misty/work/tasks/task_types";
import { Icon, PriorityMark, PropertyChip, TagDots, taskPriorityName, TaskStatusMark } from "@misty/ui-native";
import { CalendarDays, CalendarRange, Repeat, SlidersHorizontal, Tag } from "lucide-react-native";
import { View } from "react-native";
import { useChats } from "@/model/chat_store";
import { useProject, useSetup } from "@/model/task_store";
import { ProjectMark } from "./ProjectMark";
import { TaskFace } from "./TaskFace";
import type { TaskField } from "./TaskFieldSheet";
import { useTagsOf } from "./TaskItem";

/** What is set on a task, each opening its own choices. */
export function TaskChips({ task, onOpen }: { task: Omit<TaskDraft, "title" | "description">; onOpen: (field: TaskField) => void }) {
  const project = useProject(task.project_id);
  const setup = useSetup(task.project_id);
  const assignee = useChats((state) => state.people.find((person) => person.id === task.assignee_user_id));
  const labels = useTagsOf(task.label_ids);
  const due = dueState(task.due_on, !taskIsOpen(task));
  return (
    <View className="flex-row flex-wrap gap-1.5 px-4">
      <PropertyChip label="Status" value={statusChoiceName(task, setup)} mark={<TaskStatusMark status={task.status} bare />} onPress={() => onOpen("status")} />
      <PropertyChip
        label="Priority"
        value={task.priority === "none" ? "Priority" : taskPriorityName(task.priority)}
        empty={task.priority === "none"}
        mark={<PriorityMark priority={task.priority} bare />}
        onPress={() => onOpen("priority")}
      />
      <PropertyChip label="Assignee" value={assignee?.name ?? "Assign"} empty={!assignee} mark={<TaskFace personId={task.assignee_user_id} />} onPress={() => onOpen("assignee")} />
      <PropertyChip
        label="Start date"
        value={task.start_on ? `Starts ${plainDay(task.start_on)}` : "Start date"}
        empty={!task.start_on}
        mark={<Icon icon={CalendarRange} size="detail" color="cream-muted" />}
        onPress={() => onOpen("start")}
      />
      <PropertyChip
        label="Due date"
        value={task.due_on ? dueWords(task.due_on, !taskIsOpen(task)) : "Due date"}
        empty={!task.due_on}
        tone={due === "overdue" ? "failed" : due === "soon" ? "waiting" : "default"}
        mark={<Icon icon={CalendarDays} size="detail" color="cream-muted" />}
        onPress={() => onOpen("due")}
      />
      <PropertyChip
        label="Repeat"
        value={task.recurrence ? recurrenceWords(task.recurrence) : "Repeat"}
        empty={!task.recurrence}
        mark={<Icon icon={Repeat} size="detail" color="cream-muted" />}
        onPress={() => onOpen("repeat")}
      />
      <PropertyChip
        label="Labels"
        value={labels.length ? labels.map((label) => label.name).join(", ") : "Labels"}
        empty={!labels.length}
        mark={labels.length ? <TagDots tags={labels} /> : <Icon icon={Tag} size="detail" color="cream-muted" />}
        onPress={() => onOpen("labels")}
      />
      {orderedFields(setup?.fields).map((field) => {
        const words = fieldWords(field, task.fields[field.id]);
        return (
          <PropertyChip
            key={field.id}
            label={field.name}
            value={words ? `${field.name}: ${words}` : field.name}
            empty={!words}
            mark={<Icon icon={SlidersHorizontal} size="detail" color="cream-muted" />}
            onPress={() => onOpen(`field:${field.id}`)}
          />
        );
      })}
      <PropertyChip label="Project" value={project?.name ?? "Project"} empty={!project} mark={<ProjectMark id={project?.id} size="detail" />} onPress={() => onOpen("project")} />
    </View>
  );
}
