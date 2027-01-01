import type { SpaceTask, TaskAttachment } from "@misty/core/tasks/taskTypes";
import {
  ActionSheet,
  FileKindMark,
  GroupRow,
  IconButton,
  Notice,
  RowGroup,
  SectionHeading,
} from "@misty-ui/mobile";
import { useNavigation } from "@react-navigation/native";
import { Ellipsis, Trash2 } from "lucide-react-native";
import { useCallback, useEffect, useState } from "react";
import { View } from "react-native";
import { DraftFiles, useFilesOf } from "@/app/shell/DraftFiles";
import { kindOf, sizeText } from "@/features/library/kinds";
import { useDoing } from "@/state/asked";
import { me } from "@/state/chatStore";
import { useDraftFiles } from "@/state/draftFiles";
import { useTasks } from "@/state/taskStore";
import type { PagesNavigation } from "@/app/shell/pages";

/** Where files picked for a task wait until the server has them. */
export const taskFilesDraft = (id: string) => `task/${id}`;

/** A task's files. Picked ones join it as soon as they are uploaded. */
export function Files({ task, attachments }: { task: SpaceTask; attachments: TaskAttachment[] }) {
  const navigation = useNavigation<PagesNavigation>();
  const draft = taskFilesDraft(task.id);
  const waiting = useFilesOf(draft);
  const [held, setHeld] = useState<{ file: TaskAttachment; open: boolean }>();
  const removing = useDoing();
  const { problem, run } = useDoing();
  const uploaded = waiting
    .flatMap((file) => (file.state === "ready" && file.space ? file.space.attachment.id : []))
    .join(" ");
  const attach = useCallback(
    (ids: string[]) =>
      void run("attach", async () => {
        await useTasks.getState().act(task.id, (api) => api.attach(task.space_id, task.id, ids));
        const { byDraft, put } = useDraftFiles.getState();
        put(
          draft,
          (byDraft[draft] ?? []).filter(
            (file) => !file.space || !ids.includes(file.space.attachment.id),
          ),
        );
      }),
    [draft, run, task.id, task.space_id],
  );
  // Once for each file that finishes, so a refusal waits for the person instead of asking again and again.
  useEffect(() => {
    if (uploaded) attach(uploaded.split(" "));
  }, [attach, uploaded]);
  if (!attachments.length && !waiting.length) return null;
  return (
    <View className="pt-2">
      <SectionHeading title="Files" count={attachments.length || undefined} />
      {waiting.length ? (
        <View className="px-3 pb-2">
          <DraftFiles draft={draft} />
        </View>
      ) : null}
      {problem ? (
        <Notice
          tone="error"
          message={problem}
          action={
            uploaded
              ? { label: "Try again", onPress: () => attach(uploaded.split(" ")) }
              : undefined
          }
          className="mx-3 mb-2"
        />
      ) : null}
      {attachments.length ? (
        <RowGroup>
          {attachments.map((file) => (
            <GroupRow
              key={file.id}
              face={<FileKindMark bare kind={kindOf(file.name)} />}
              label={file.name}
              lines={1}
              line={sizeText(file.byte_size)}
              onPress={() =>
                navigation.navigate("Attachment", {
                  id: file.id,
                  spaceId: task.space_id,
                  name: file.name,
                  size: file.byte_size,
                })
              }
              end={
                file.uploader_user_id === me || task.can_manage ? (
                  <IconButton
                    label={`More for ${file.name}`}
                    icon={Ellipsis}
                    onPress={() => setHeld({ file, open: true })}
                  />
                ) : undefined
              }
            />
          ))}
        </RowGroup>
      ) : null}
      {removing.problem ? (
        <Notice tone="error" message={removing.problem} className="mx-3 mt-2" />
      ) : null}
      <ActionSheet
        open={Boolean(held?.open)}
        onClose={() => setHeld((now) => now && { ...now, open: false })}
        label={held?.file.name ?? "File"}
        rows={
          held
            ? [
                {
                  label: "Remove",
                  icon: Trash2,
                  danger: true,
                  onPress: () =>
                    void removing.run("remove", () =>
                      useTasks
                        .getState()
                        .act(task.id, (api) => api.detach(task.space_id, task.id, held.file.id)),
                    ),
                },
              ]
            : []
        }
      />
    </View>
  );
}
