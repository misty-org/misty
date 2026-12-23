import { BottomSheet, Button, useThemeColor } from "@misty/ui-native";
import { useState } from "react";
import { TextInput, View } from "react-native";
import { me } from "@/model/chat_store";
import { useTasks } from "@/model/task_store";
import type { TaskChange, TaskFields } from "@/model/task_types";
import { TaskChips } from "./TaskChips";
import { TaskFieldSheet, type TaskField } from "./TaskFieldSheet";

/** Writes a new task. It starts where the list is: in the open project, or on the person's own list. */
export function NewTaskSheet({ open, onClose }: { open: boolean; onClose: () => void }) {
  const { projects, scope, add } = useTasks();
  const [title, setTitle] = useState("");
  const [description, setDescription] = useState("");
  const [field, setField] = useState<TaskField>();
  const blank = (projectId: string): TaskFields => ({
    projectId,
    status: "todo",
    priority: "none",
    assigneeId: scope === "mine" ? me : undefined,
    labelIds: [],
  });
  const here = projects.find((project) => project.id === scope)?.id;
  const [fields, setFields] = useState(() => blank(here ?? projects[0]?.id ?? ""));
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    // What was typed before it was closed is still there. An empty one starts again from the list.
    if (open && !title.trim() && !description.trim()) setFields(blank(here ?? fields.projectId));
  }
  const muted = useThemeColor("cream-muted");
  const bright = useThemeColor("cream-bright");

  const change = (next: TaskChange) =>
    setFields((now) => {
      const spaceOf = (id?: string) => projects.find((project) => project.id === id)?.spaceId;
      // People and labels belong to a Space, so they don't follow a task into another.
      const left = next.projectId && spaceOf(next.projectId) !== spaceOf(now.projectId);
      return { ...now, ...(left ? { labelIds: [], assigneeId: now.assigneeId === me ? me : undefined } : {}), ...next };
    });
  const create = () => {
    if (!title.trim() || !fields.projectId) return;
    add({ ...fields, title: title.trim(), description: description.trim() });
    setTitle("");
    setDescription("");
    onClose();
  };
  return (
    <BottomSheet
      full
      open={open}
      onClose={onClose}
      label="New task"
      footer={
        <View className="flex-row gap-2 px-3 pt-2">
          <Button size="lg" variant="quiet" label="Cancel" onPress={onClose} className="flex-1" />
          <Button size="lg" variant="primary" label="Create task" disabled={!title.trim() || !fields.projectId} onPress={create} className="flex-1" />
        </View>
      }
    >
      <TextInput
        autoFocus
        value={title}
        onChangeText={setTitle}
        placeholder="Task title"
        accessibilityLabel="Task title"
        placeholderTextColor={muted}
        selectionColor={bright}
        maxLength={240}
        returnKeyType="done"
        onSubmitEditing={create}
        className="mx-4 min-h-10 py-1 font-sans text-[20px] font-semibold text-cream-bright"
      />
      <TextInput
        multiline
        scrollEnabled={false}
        value={description}
        onChangeText={setDescription}
        placeholder="Add description…"
        accessibilityLabel="Description"
        placeholderTextColor={muted}
        selectionColor={bright}
        className="mx-4 mb-3 min-h-20 py-1 font-sans text-[16px] text-cream"
      />
      <TaskChips task={fields} onOpen={setField} />
      <TaskFieldSheet field={field} task={fields} onChange={change} onClose={() => setField(undefined)} />
    </BottomSheet>
  );
}
