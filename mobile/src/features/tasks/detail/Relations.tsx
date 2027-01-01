import { relationKind, type TaskDetail, type TaskRelationKind } from "@misty/core/tasks/taskTypes";
import { ActionSheet, Notice, SectionHeading, TaskRow } from "@misty-ui/mobile";
import { Unlink } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { useChats } from "@/state/chatStore";
import { useTasks } from "@/state/taskStore";
import { TaskFace } from "../TaskFace";

export const relationTitles: Record<TaskRelationKind, string> = {
  blocked_by: "Blocked by",
  blocks: "Blocks",
  related: "Related",
  duplicate: "Duplicate of",
  duplicated_by: "Duplicated by",
};
const order: TaskRelationKind[] = ["blocked_by", "blocks", "related", "duplicate", "duplicated_by"];

/** The tasks this one waits for, holds up or goes with. */
export function Relations({
  detail: { task, relations },
  onOpen,
}: {
  detail: TaskDetail;
  onOpen: (id: string) => void;
}) {
  const people = useChats((state) => state.people);
  const [held, setHeld] = useState<{ id: string; key: string; open: boolean }>();
  const { problem, run } = useDoing();
  if (!relations.length) return null;
  return (
    <>
      {order.map((kind) => {
        const inside = relations.filter((relation) => relationKind(relation) === kind);
        return inside.length ? (
          <View key={kind} className="pt-2">
            <SectionHeading title={relationTitles[kind]} count={inside.length} />
            {inside.map(({ id, task: other }) => {
              const assignee = people.find((person) => person.id === other.assignee_user_id);
              return (
                <TaskRow
                  key={id}
                  taskKey={other.key}
                  title={other.title}
                  status={other.status}
                  priority={other.priority}
                  assignee={assignee ? <TaskFace personId={assignee.id} /> : undefined}
                  assigneeName={assignee?.name}
                  onPress={() => onOpen(other.id)}
                  onLongPress={() => setHeld({ id, key: other.key, open: true })}
                />
              );
            })}
          </View>
        ) : null;
      })}
      {problem ? <Notice tone="error" message={problem} className="mx-3 my-1" /> : null}
      <ActionSheet
        open={Boolean(held?.open)}
        onClose={() => setHeld((now) => now && { ...now, open: false })}
        label={held?.key ?? "Relation"}
        rows={
          held
            ? [
                {
                  label: `Unlink ${held.key}`,
                  icon: Unlink,
                  danger: true,
                  onPress: () =>
                    void run("unlink", () =>
                      useTasks
                        .getState()
                        .act(task.id, (api) => api.removeRelation(task.space_id, task.id, held.id)),
                    ),
                },
              ]
            : []
        }
      />
    </>
  );
}
