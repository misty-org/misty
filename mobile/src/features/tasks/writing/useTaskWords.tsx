import { readTaskLink } from "@misty/core/tasks/taskCopy";
import { artifactFileScheme, taskFileScheme } from "@misty/core/tasks/taskWriting";
import type { MarkdownProps } from "@misty-ui/mobile";
import * as Clipboard from "expo-clipboard";
import { useCallback, useMemo } from "react";
import { Linking } from "react-native";
import { useChats } from "@/state/chatStore";
import { useTasks } from "@/state/taskStore";
import { phoneWord } from "@/app/shell/thisPhone";
import { isDrawn, TaskImage } from "./TaskImage";
import type { SpaceTask, TaskAttachment } from "@misty/core/tasks/taskTypes";
import { useNavigation } from "@react-navigation/native";
import type { PagesNavigation } from "@/app/shell/pages";

const noFiles: TaskAttachment[] = [];

/** How a task's words are drawn and what is pressed in them: its files and pictures, people, and other tasks by key or link. */
export function useTaskWords(
  task: Pick<SpaceTask, "id" | "space_id">,
  names: readonly string[],
  onPerson: (id: string | undefined) => void,
): Omit<MarkdownProps, "text" | "onCheck" | "selectable"> {
  const navigation = useNavigation<PagesNavigation>();
  const spaceId = task.space_id;
  const attachments = useTasks((state) => state.details[task.id]?.attachments) ?? noFiles;
  const openTask = useCallback(
    (id: string, space: string) => navigation.push("Task", { id, spaceId: space }),
    [navigation],
  );
  const onLink = useCallback(
    (url: string) => {
      const linked = readTaskLink(url);
      if (linked) return openTask(linked.taskId, linked.spaceId);
      if (url.startsWith(artifactFileScheme))
        return navigation.navigate("File", { id: url.slice(artifactFileScheme.length) });
      if (url.startsWith(taskFileScheme)) {
        const id = url.slice(taskFileScheme.length);
        const file = attachments.find((item) => item.id === id);
        return navigation.navigate("Attachment", {
          id,
          spaceId,
          name: file?.name ?? "File",
          size: file?.byte_size ?? 0,
        });
      }
      void Linking.openURL(url).catch(() =>
        useTasks.setState({ problem: `Nothing on this ${phoneWord} opens that link.` }),
      );
    },
    [attachments, navigation, openTask, spaceId],
  );
  const openKey = useCallback(
    (key: string) => {
      const found = useTasks
        .getState()
        .tasks.find((item) => item.key === key && item.space_id === spaceId);
      return found && found.id !== task.id ? () => openTask(found.id, spaceId) : undefined;
    },
    [openTask, spaceId, task.id],
  );
  const drawImage = useCallback(
    (image: { url: string; alt: string; title: string }) =>
      isDrawn(image.url) ? <TaskImage {...image} spaceId={spaceId} /> : undefined,
    [spaceId],
  );
  const onMention = useCallback(
    (name: string) =>
      onPerson(useChats.getState().people.find((person) => person.name === name)?.id),
    [onPerson],
  );
  const onCopy = useCallback((code: string) => void Clipboard.setStringAsync(code), []);
  return useMemo(
    () => ({ onLink, openKey, drawImage, mentions: names, onMention, onCopy }),
    [drawImage, names, onCopy, onLink, onMention, openKey],
  );
}
