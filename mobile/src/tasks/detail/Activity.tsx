import { said, who } from "@misty/work/tasks/task_activity";
import type { TaskComment, TaskDetail } from "@misty/work/tasks/task_types";
import { ActionSheet, ActivityComment, ActivityLine, afterSheet, MessageText, Notice, SectionHeading } from "@misty/ui-native";
import * as Clipboard from "expo-clipboard";
import { Copy, Pencil, Trash2 } from "lucide-react-native";
import { useMemo, useState } from "react";
import { View } from "react-native";
import { Face } from "@/chats/Face";
import { PersonSheet } from "@/chats/PersonSheet";
import { shortTime } from "@/chats/time";
import { useDoing } from "@/model/asked";
import { useChats } from "@/model/chat_store";
import { useTaskPeople, useTasks } from "@/model/task_store";
import { ActivityMark } from "../ActivityMark";
import { TaskFace } from "../TaskFace";

/** What was done to the task and said about it, oldest first. */
export function Activity({ detail, names, editingId, onEdit }: { detail: TaskDetail; names: string[]; editingId?: string; onEdit: (comment: TaskComment) => void }) {
  const { activity, comments, task } = detail;
  const people = useChats((state) => state.people);
  const everyone = useTaskPeople();
  const labels = useTasks((state) => state.labels);
  const [held, setHeld] = useState<{ comment: TaskComment; open: boolean }>();
  const [personId, setPersonId] = useState<string>();
  const { problem, run } = useDoing();
  const items = useMemo(
    () =>
      [
        ...activity.map((entry) => ({ id: `entry-${entry.id}`, at: Date.parse(entry.created_at), entry, comment: undefined })),
        ...comments.map((comment) => ({ id: comment.id, at: Date.parse(comment.created_at), entry: undefined, comment })),
      ].sort((a, b) => a.at - b.at),
    [activity, comments],
  );
  if (!items.length) return null;
  return (
    <View className="pt-2">
      <SectionHeading title="Activity" />
      {problem ? <Notice tone="error" message={problem} className="mx-3 my-1" /> : null}
      {items.map(({ id, at, entry, comment }) => {
        if (entry) return <ActivityLine key={id} mark={<ActivityMark entry={entry} />} name={who(everyone, entry.actor_user_id, entry.actor_github)} text={said(entry, everyone, labels)} when={shortTime(at)} />;
        if (!comment) return null;
        const person = people.find((item) => item.id === comment.author_user_id);
        const name = who(everyone, comment.author_user_id);
        return (
          <ActivityComment
            key={id}
            face={person ? <Face person={person} size="xs" /> : <TaskFace />}
            name={name}
            when={shortTime(at)}
            spoken={`${name}, ${shortTime(at)}. ${comment.body.replace(/[`*]/g, "")}${comment.edited_at ? ", edited" : ""}`}
            active={id === editingId}
            onOpenPerson={() => setPersonId(person?.id)}
            onLongPress={() => setHeld({ comment, open: true })}
            accessibilityActions={[{ name: "more", label: "Comment actions" }]}
            onAccessibilityAction={() => setHeld({ comment, open: true })}
          >
            <MessageText
              text={comment.body}
              mentions={names}
              edited={Boolean(comment.edited_at)}
              onMention={(name) => setPersonId(people.find((item) => item.name === name)?.id)}
            />
          </ActivityComment>
        );
      })}
      <ActionSheet
        open={Boolean(held?.open)}
        onClose={() => setHeld((now) => now && { ...now, open: false })}
        label="Comment actions"
        rows={
          held
            ? [
                // The message box can't take focus until the sheet over it is gone.
                ...(held.comment.can_edit ? [{ label: "Edit", icon: Pencil, onPress: () => afterSheet(() => onEdit(held.comment)) }] : []),
                { label: "Copy", icon: Copy, onPress: () => void Clipboard.setStringAsync(held.comment.body) },
                ...(held.comment.can_edit ? [{ label: "Delete", icon: Trash2, danger: true, onPress: () => void run("delete", () => useTasks.getState().act(task.id, (api) => api.deleteComment(task.space_id, held.comment.id))) }] : []),
              ]
            : []
        }
      />
      <PersonSheet personId={personId} onClose={() => setPersonId(undefined)} />
    </View>
  );
}
