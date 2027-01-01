import { cycleName } from "@misty/core/tasks/cycles";
import { estimateName } from "@misty/core/tasks/estimates";
import { statusChoiceName } from "@misty/core/tasks/taskColumns";
import { dueState, dueWords, plainDay } from "@misty/core/tasks/taskDates";
import type { TaskDraft } from "@misty/core/tasks/taskDraft";
import { fieldWords, orderedFields } from "@misty/core/tasks/taskFields";
import { recurrenceWords } from "@misty/core/tasks/recurrence";
import { taskIsOpen } from "@misty/core/tasks/taskTypes";
import {
  Icon,
  PriorityMark,
  PropertyChip,
  TagDots,
  taskPriorityName,
  TaskStatusMark,
} from "@misty-ui/mobile";
import { CalendarDays, CalendarRange, Repeat, SlidersHorizontal, Tag } from "lucide-react-native";
import { View } from "react-native";
import { useChats } from "@/state/chatStore";
import { useProject, useSetup, useTasks, useTeam } from "@/state/taskStore";
import { ProjectMark } from "./ProjectMark";
import { TaskFace } from "./TaskFace";
import { fieldIcons, type TaskField } from "./TaskFieldSheet";
import { useTagsOf } from "./TaskItem";
import { TeamMark } from "./TeamMark";

/** What is set on a task, each opening its own choices. */
export function TaskChips({
  task,
  onOpen,
}: {
  task: Omit<TaskDraft, "title" | "description">;
  onOpen: (field: TaskField) => void;
}) {
  const team = useTeam(task.team_id);
  const setup = useSetup(task.team_id);
  const project = useProject(task.project_id);
  const cycle = useTasks((state) => state.cycles.find((item) => item.id === task.cycle_id));
  // What the team doesn't use isn't offered, but a task that has it shows it.
  const mayHaveProject = useTasks((state) =>
    state.projects.some((item) => !item.archived_at && item.team_ids.includes(task.team_id)),
  );
  const mayHaveCycle = useTasks((state) =>
    state.cycles.some((item) => item.team_id === task.team_id && !item.completed_at),
  );
  const sized = task.estimate !== undefined;
  const assignee = useChats((state) =>
    state.people.find((person) => person.id === task.assignee_user_id),
  );
  const labels = useTagsOf(task.label_ids);
  const due = dueState(task.due_on, !taskIsOpen(task));
  return (
    <View className="flex-row flex-wrap gap-1.5 px-4">
      <PropertyChip
        label="Status"
        value={statusChoiceName(task, setup)}
        mark={<TaskStatusMark status={task.status} bare />}
        onPress={() => onOpen("status")}
      />
      <PropertyChip
        label="Priority"
        value={task.priority === "none" ? "Priority" : taskPriorityName(task.priority)}
        empty={task.priority === "none"}
        mark={<PriorityMark priority={task.priority} bare />}
        onPress={() => onOpen("priority")}
      />
      <PropertyChip
        label="Assignee"
        value={assignee?.name ?? "Assign"}
        empty={!assignee}
        mark={<TaskFace personId={task.assignee_user_id} />}
        onPress={() => onOpen("assignee")}
      />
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
        mark={
          labels.length ? (
            <TagDots tags={labels} />
          ) : (
            <Icon icon={Tag} size="detail" color="cream-muted" />
          )
        }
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
      {project || mayHaveProject ? (
        <PropertyChip
          label="Project"
          value={project?.name ?? "Project"}
          empty={!project}
          mark={<ProjectMark id={project?.id} size="detail" />}
          onPress={() => onOpen("project")}
        />
      ) : null}
      {cycle || mayHaveCycle ? (
        <PropertyChip
          label="Cycle"
          value={cycle ? cycleName(cycle) : "Cycle"}
          empty={!cycle}
          mark={<Icon icon={fieldIcons.cycle} size="detail" color="cream-muted" />}
          onPress={() => onOpen("cycle")}
        />
      ) : null}
      {sized || setup?.estimates ? (
        <PropertyChip
          label="Estimate"
          value={sized ? estimateName(task.estimate!, setup?.estimates) : "Estimate"}
          empty={!sized}
          mark={<Icon icon={fieldIcons.estimate} size="detail" color="cream-muted" />}
          onPress={() => onOpen("estimate")}
        />
      ) : null}
      <PropertyChip
        label="Team"
        value={team?.name ?? "Team"}
        empty={!team}
        mark={<TeamMark id={team?.id} size="detail" />}
        onPress={() => onOpen("team")}
      />
    </View>
  );
}
