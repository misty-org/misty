import { queryMatches } from "@misty/work/tasks/taskView";
import type { SpaceTask } from "@misty/work/tasks/taskTypes";
import { BottomSheet, Button, SearchField, Text } from "@misty-ui/mobile";
import { useState } from "react";
import { useTasks } from "@/model/taskStore";
import { TaskItem } from "./TaskItem";

const most = 30;

/** Finds another task of the same Space, by its key or its words. */
export function TaskPickSheet({
  title,
  task,
  leaveOut,
  onPick,
  onClose,
}: {
  /** Nothing is open while it is undefined. */ title?: string;
  task: SpaceTask;
  leaveOut: readonly string[];
  onPick: (task: SpaceTask) => void;
  onClose: () => void;
}) {
  const [query, setQuery] = useState("");
  const [last, setLast] = useState(title);
  if (title !== last && title) {
    setLast(title);
    setQuery("");
  }
  const tasks = useTasks((state) => state.tasks);
  const found = tasks.filter(
    (item) =>
      item.space_id === task.space_id &&
      item.id !== task.id &&
      !item.archived_at &&
      !leaveOut.includes(item.id) &&
      queryMatches(item, query),
  );
  return (
    <BottomSheet
      full
      open={Boolean(title)}
      onClose={onClose}
      title={title ?? last}
      footer={
        <Button
          size="lg"
          variant="secondary"
          label="Cancel"
          onPress={onClose}
          className="mx-3 mt-2"
        />
      }
    >
      <SearchField
        autoFocus
        label="Search tasks"
        value={query}
        onChangeText={setQuery}
        className="mx-3 mb-2"
      />
      {found.slice(0, most).map((item) => (
        <TaskItem
          key={item.id}
          task={item}
          onPress={() => {
            onPick(item);
            onClose();
          }}
        />
      ))}
      {found.length ? null : (
        <Text tone="muted" className="px-6 pt-4 text-center">
          {query.trim()
            ? `No task matches “${query.trim()}”`
            : "There are no other tasks in this Space."}
        </Text>
      )}
    </BottomSheet>
  );
}
