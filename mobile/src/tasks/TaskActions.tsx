import { taskLink, taskMarkdown } from "@misty/work/tasks/taskCopy";
import { nudge, type Nudge } from "@misty/work/tasks/taskMoves";
import { taskIsOpen, type SpaceTask } from "@misty/work/tasks/taskTypes";
import { ActionSheet, afterSheet, ConfirmSheet } from "@misty-ui/mobile";
import * as Clipboard from "expo-clipboard";
import {
  Archive,
  ArchiveRestore,
  ArrowDown,
  ArrowDownToLine,
  ArrowUp,
  ArrowUpDown,
  ArrowUpFromLine,
  ArrowUpToLine,
  Copy,
  CopyPlus,
  FileText,
  Hash,
  Link2,
  ListChecks,
  Pencil,
  TextCursorInput,
  Trash2,
  type LucideIcon,
} from "lucide-react-native";
import { useState } from "react";
import { reasonOf } from "@/model/reason";
import { changeTask, useTasks } from "@/model/taskStore";
import { fieldIcons, fieldNames, TaskFieldSheet, type TaskField } from "./TaskFieldSheet";

/** What a press on a task opened: everything that can be done to it, or the choices for one thing. */
export type TaskStep = "menu" | "move" | "copy" | TaskField;

const moves: { to: Nudge; label: string; icon: LucideIcon }[] = [
  { to: "up", label: "Move up", icon: ArrowUp },
  { to: "down", label: "Move down", icon: ArrowDown },
  { to: "top", label: "Move to the top", icon: ArrowUpToLine },
  { to: "bottom", label: "Move to the bottom", icon: ArrowDownToLine },
];

/** The sheets that change a task that exists. Why something failed is shown with the tasks. */
export function TaskActions({
  task,
  step,
  fields,
  listed,
  onPick,
  onEdit,
  onStep,
  onOpen,
  onGone,
}: {
  task: SpaceTask;
  step?: TaskStep;
  /** What the menu offers to set, for a place that doesn't show it already. */
  fields: readonly Exclude<TaskField, `field:${string}`>[];
  /** The tasks it stands among, in a list that is sorted by hand. */
  listed?: readonly SpaceTask[];
  /** Starts picking several, with this one picked. */
  onPick?: () => void;
  /** Writes its title and description on. */
  onEdit?: () => void;
  onStep: (step?: TaskStep) => void;
  /** Opens the copy that was made. */
  onOpen: (id: string) => void;
  /** It was archived or deleted. */
  onGone?: () => void;
}) {
  const [deleting, setDeleting] = useState(false);
  const { change, move, duplicate, remove } = useTasks.getState();
  const tell = (work: Promise<unknown>) =>
    void work.catch((reason) => useTasks.setState({ problem: reasonOf(reason) }));
  const close = () => onStep(undefined);
  const copy = (label: string, icon: LucideIcon, text: string) => ({
    label,
    icon,
    onPress: () => void Clipboard.setStringAsync(text),
  });
  const places = moves.flatMap(({ to, ...row }) => {
    const change = listed && nudge(task, listed, to);
    return change ? { ...row, onPress: () => changeTask(task.id, change) } : [];
  });
  const backlog = task.status === "backlog";
  return (
    <>
      <ActionSheet
        open={step === "menu"}
        onClose={close}
        label="Task actions"
        rows={[
          ...(onEdit ? [{ label: "Edit", icon: Pencil, onPress: () => afterSheet(onEdit) }] : []),
          ...fields.map((field) => ({
            label: field === "team" ? "Move to team" : fieldNames[field],
            icon: fieldIcons[field],
            onPress: () => afterSheet(() => onStep(field)),
          })),
          ...(places.length
            ? [
                {
                  label: "Move in the list",
                  icon: ArrowUpDown,
                  onPress: () => afterSheet(() => onStep("move")),
                },
              ]
            : []),
          ...(taskIsOpen(task)
            ? [
                {
                  label: backlog ? "Move to board" : "Move to backlog",
                  icon: backlog ? ArrowUpFromLine : ArrowDownToLine,
                  onPress: () => changeTask(task.id, { status: backlog ? "todo" : "backlog" }),
                },
              ]
            : []),
          { label: "Copy", icon: Copy, onPress: () => afterSheet(() => onStep("copy")) },
          {
            label: "Duplicate",
            icon: CopyPlus,
            onPress: () => tell(duplicate(task.id).then((made) => onOpen(made.id))),
          },
          ...(onPick ? [{ label: "Pick several", icon: ListChecks, onPress: onPick }] : []),
          ...(task.can_manage
            ? [
                {
                  label: task.archived_at ? "Bring back" : "Archive",
                  icon: task.archived_at ? ArchiveRestore : Archive,
                  onPress: () =>
                    tell(
                      change(task.id, { archived: !task.archived_at }).then(() =>
                        task.archived_at ? undefined : onGone?.(),
                      ),
                    ),
                },
                {
                  label: "Delete",
                  icon: Trash2,
                  danger: true,
                  onPress: () => afterSheet(() => setDeleting(true)),
                },
              ]
            : []),
        ]}
      />
      <ActionSheet open={step === "move"} onClose={close} label="Move in the list" rows={places} />
      <ActionSheet
        open={step === "copy"}
        onClose={close}
        label="Copy"
        rows={[
          copy("Copy link", Link2, taskLink(task)),
          { ...copy("Copy key", Hash, task.key), detail: task.key },
          copy("Copy title", TextCursorInput, task.title),
          copy("Copy as Markdown", FileText, taskMarkdown(task)),
        ]}
      />
      <TaskFieldSheet
        field={step === "menu" || step === "move" || step === "copy" ? undefined : step}
        task={task}
        onChange={(next) => changeTask(task.id, next)}
        onMove={(teamId) => tell(move(task.id, teamId))}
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
