import { gettingStartedCards } from "@misty/work/tasks/getting_started";
import type { SpaceTask } from "@misty/work/tasks/task_types";
import { IconButton, OptionRow, SectionHeading, TaskStatusMark } from "@misty/ui-native";
import { X } from "lucide-react-native";
import { View } from "react-native";
import { useTasks } from "@/model/task_store";

/** The first steps of a project that was just made. Each opens the task that explains it. */
export function Started({ projectId, onOpen }: { projectId: string; onOpen: (task: Pick<SpaceTask, "id" | "space_id">) => void }) {
  const started = useTasks((state) => state.started[projectId]);
  const tasks = useTasks((state) => state.tasks);
  const spaceId = useTasks((state) => state.projects.find((item) => item.id === projectId)?.space_id);
  if (!started || started.hidden || !spaceId || started.tasks.length !== gettingStartedCards.length) return null;
  // One that isn't among the open tasks anymore was finished.
  const steps = gettingStartedCards.map(({ label }, index) => {
    const id = started.tasks[index]!;
    return { id, label, status: tasks.find((task) => task.id === id)?.status ?? "done" };
  });
  return (
    <View className="pb-2">
      <SectionHeading
        title={`Get started, ${steps.filter((step) => step.status === "done").length} of ${steps.length}`}
        end={<IconButton label="Hide the first steps" icon={X} onPress={() => useTasks.getState().hideStarted(projectId)} />}
      />
      {steps.map(({ id, label, status }) => <OptionRow key={id} label={label} mark={<TaskStatusMark status={status} bare />} onPress={() => onOpen({ id, space_id: spaceId })} />)}
    </View>
  );
}
