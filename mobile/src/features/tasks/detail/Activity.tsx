import { doer, said, who } from "@misty/core/tasks/taskActivity";
import type { TaskComment, TaskDetail } from "@misty/core/tasks/taskTypes";
import { ActionSheet, ActivityComment, ActivityLine, afterSheet, ConfirmSheet, Markdown, SectionHeading, Text, type MarkdownProps } from "@misty-ui/mobile";
import * as Clipboard from "expo-clipboard";
import { Copy, Pencil, Trash2 } from "lucide-react-native";
import { useMemo, useState } from "react";
import { View } from "react-native";
import { Face } from "@/features/spaces/chats/Face";
import { shortTime } from "@/features/spaces/chats/time";
import { useChats } from "@/state/chatStore";
import { useTaskPeople, useTasks } from "@/state/taskStore";
import { ActivityMark } from "../ActivityMark";
import { TaskFace } from "../TaskFace";

/** What was done to the task and said about it, oldest first. */
export function Activity({ detail, words, onPerson, editingId, onEdit }: { detail: TaskDetail; /** How what was said is drawn. */ words: Omit<MarkdownProps, "text">; onPerson: (id: string | undefined) => void; editingId?: string; onEdit: (comment: TaskComment) => void }) {
  const { activity, comments, task } = detail;
  const people = useChats((state) => state.people);
  const everyone = useTaskPeople();
  const labels = useTasks((state) => state.labels);
  const [held, setHeld] = useState<{ comment: TaskComment; open: boolean }>();
  const [deleting, setDeleting] = useState(false);
  const items = useMemo(
    () =>
      [
        ...activity.map((entry) => ({ id: `entry-${entry.id}`, at: Date.parse(entry.created_at), entry, comment: undefined })),
        ...comments.map((comment) => ({ id: comment.id, at: Date.parse(comment.created_at), entry: undefined, comment })),
      ].sort((a, b) => a.at - b.at),
    [activity, comments],
  );
  return (
    <View className="pt-2">
      <SectionHeading title="Activity" />
      {items.length ? null : <Text tone="muted" className="px-4 py-2">No activity yet</Text>}
      {items.map(({ id, at, entry, comment }) => {
        if (entry) return <ActivityLine key={id} mark={<ActivityMark entry={entry} />} name={doer(everyone, entry)} text={said(entry, everyone, labels)} when={shortTime(at)} />;
        if (!comment) return null;
        const person = people.find((item) => item.id === comment.author_user_id);
        const name = who(everyone, comment.author_user_id);
        return (
          <ActivityComment
            key={id}
            face={person ? <Face person={person} size="xs" /> : <TaskFace />}
            name={name}
            when={shortTime(at)}
            spoken={`${name}, ${shortTime(at)}. ${comment.body.replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1").replace(/[`*]/g, "")}${comment.edited_at ? ", edited" : ""}`}
            active={id === editingId}
            onOpenPerson={() => onPerson(person?.id)}
            onLongPress={() => setHeld({ comment, open: true })}
            accessibilityActions={[{ name: "more", label: "Comment actions" }]}
            onAccessibilityAction={() => setHeld({ comment, open: true })}
          >
            <Markdown {...words} text={comment.body} selectable={false} />
            {comment.edited_at ? <Text size="micro" tone="muted">(edited)</Text> : null}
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
                ...(held.comment.can_edit ? [{ label: "Delete", icon: Trash2, danger: true, onPress: () => afterSheet(() => setDeleting(true)) }] : []),
              ]
            : []
        }
      />
      <ConfirmSheet
        open={deleting}
        onClose={() => setDeleting(false)}
        title="Delete comment?"
        body="This comment goes for good."
        confirm="Delete"
        danger
        onConfirm={() => held && useTasks.getState().act(task.id, (api) => api.deleteComment(task.space_id, held.comment.id))}
      />
    </View>
  );
}
