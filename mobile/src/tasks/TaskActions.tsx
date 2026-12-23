import type { SpaceTask } from "@misty/work/tasks/task_types";
import { ActionSheet, afterSheet, ConfirmSheet } from "@misty/ui-native";
import * as Clipboard from "expo-clipboard";
import { Archive, ArchiveRestore, Copy, CopyPlus, Trash2 } from "lucide-react-native";
import { useState } from "react";
import { reasonOf } from "@/model/asked";
import { changeTask, useTasks } from "@/model/task_store";
import { fieldIcons, fieldNames, TaskFieldSheet, type TaskField } from "./TaskFieldSheet";

/** What a press on a task opened: everything that can be done to it, or the choices for one thing. */
export type TaskStep = "menu" | TaskField;

/** The sheets that change a task that exists. Why something failed is shown with the tasks. */
export function TaskActions({
  task,
  step,
  fields,
  onStep,
  onOpen,
  onGone,
}: {
  task: SpaceTask;
  step?: TaskStep;
  /** What the menu offers to set, for a place that doesn't show it already. */
  fields: readonly Exclude<TaskField, `field:${string}`>[];
  onStep: (step?: TaskStep) => void;
  /** Opens the copy that was made. */
  onOpen: (id: string) => void;
  /** It was archived or deleted. */
  onGone?: () => void;
}) {
  const [deleting, setDeleting] = useState(false);
  const { change, move, duplicate, remove } = useTasks.getState();
  const tell = (work: Promise<unknown>) => void work.catch((reason) => useTasks.setState({ problem: reasonOf(reason) }));
  const close = () => onStep(undefined);
  return (
    <>
      <ActionSheet
        open={step === "menu"}
        onClose={close}
        label="Task actions"
        rows={[
          ...fields.map((field) => ({ label: field === "project" ? "Move to project" : fieldNames[field], icon: fieldIcons[field], onPress: () => afterSheet(() => onStep(field)) })),
          { label: "Copy key", detail: task.key, icon: Copy, onPress: () => void Clipboard.setStringAsync(task.key) },
          { label: "Duplicate", icon: CopyPlus, onPress: () => tell(duplicate(task.id).then((made) => onOpen(made.id))) },
          {
            label: task.archived_at ? "Bring back" : "Archive",
            icon: task.archived_at ? ArchiveRestore : Archive,
            onPress: () => tell(change(task.id, { archived: !task.archived_at }).then(() => (task.archived_at ? undefined : onGone?.()))),
          },
          ...(task.can_manage ? [{ label: "Delete", icon: Trash2, danger: true, onPress: () => afterSheet(() => setDeleting(true)) }] : []),
        ]}
      />
      <TaskFieldSheet
        made
        field={step === "menu" ? undefined : step}
        task={task}
        onChange={(next) => changeTask(task.id, next)}
        onMove={(projectId) => tell(move(task.id, projectId))}
        onClose={close}
      />
      <ConfirmSheet
        open={deleting}
        onClose={() => setDeleting(false)}
        title={`Delete ${task.key}?`}
        body={`“${task.title}” and its comments go for good.`}
        confirm="Delete"
        danger
        onConfirm={async () => {
          await remove(task.id);
          onGone?.();
        }}
      />
    </>
  );
}
