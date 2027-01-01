import type { SpaceTask } from "@misty/core/tasks/taskTypes";
import { Icon, Notice, SectionHeading, useThemeColor } from "@misty-ui/mobile";
import { Plus } from "lucide-react-native";
import { useState } from "react";
import { TextInput, View } from "react-native";
import { useDoing } from "@/state/asked";
import { changeTask, useTasks } from "@/state/taskStore";
import { TaskFieldSheet } from "../TaskFieldSheet";
import { TaskItem } from "../TaskItem";

/** The parts a task is split into, and a row that adds one after another. */
export function Subtasks({
  task,
  subtasks,
  adding,
  onAdding,
  onOpen,
}: {
  task: SpaceTask;
  subtasks: SpaceTask[];
  adding: boolean;
  onAdding: (adding: boolean) => void;
  onOpen: (id: string) => void;
}) {
  const [draft, setDraft] = useState("");
  const { problem, run } = useDoing();
  const [changingId, setChangingId] = useState<string>();
  const [changing, setChanging] = useState(false);
  const muted = useThemeColor("cream-muted");
  const bright = useThemeColor("cream-bright");
  const changed = subtasks.find((item) => item.id === changingId);
  const create = () => {
    const title = draft.trim();
    if (!title) return;
    // Ready for the next one. A title that couldn't be saved comes back.
    setDraft("");
    void run("add", () =>
      useTasks
        .getState()
        .create(task.space_id, {
          team_id: task.team_id,
          title,
          status: task.status === "backlog" ? "backlog" : "todo",
          parent_task_id: task.id,
        }),
    ).then((worked) => {
      if (!worked) setDraft((now) => now || title);
    });
  };
  return (
    <View className="pt-2">
      {subtasks.length ? <SectionHeading title="Subtasks" count={subtasks.length} /> : null}
      {[...subtasks]
        .sort((a, b) => a.number - b.number)
        .map((item) => (
          <TaskItem
            key={item.id}
            task={item}
            onPress={() => onOpen(item.id)}
            onStatus={() => {
              setChangingId(item.id);
              setChanging(true);
            }}
          />
        ))}
      {problem ? <Notice tone="error" message={problem} className="mx-3 my-1" /> : null}
      {adding || draft ? (
        <View className="min-h-10 flex-row items-center gap-3 px-4">
          <Icon icon={Plus} color="cream-muted" />
          <TextInput
            autoFocus
            value={draft}
            onChangeText={setDraft}
            placeholder="Subtask title"
            accessibilityLabel="Subtask title"
            placeholderTextColor={muted}
            selectionColor={bright}
            maxLength={240}
            returnKeyType="next"
            submitBehavior="submit"
            onSubmitEditing={create}
            onBlur={() => {
              create();
              onAdding(false);
            }}
            className="min-w-0 flex-1 py-2 font-sans text-[16px] text-cream"
          />
        </View>
      ) : null}
      {changed ? (
        <TaskFieldSheet
          field={changing ? "status" : undefined}
          task={changed}
          onChange={(change) => changeTask(changed.id, change)}
          onMove={() => undefined}
          onClose={() => setChanging(false)}
        />
      ) : null}
    </View>
  );
}
