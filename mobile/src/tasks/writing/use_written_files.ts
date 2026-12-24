import { isImageType, taskFileMarkdown } from "@misty/work/tasks/task_writing";
import type { SpaceTask } from "@misty/work/tasks/task_types";
import { useEffect, useRef } from "react";
import { useFilePicks, useFilesOf } from "@/files/DraftFiles";
import { useDoing } from "@/model/asked";
import { useDraftFiles, type DraftFile } from "@/model/draft_files";
import { useTasks } from "@/model/task_store";
import { putBlock } from "./marks";
import type { Writing } from "./use_writing";

/** Puts picked files in a task's words. Each is uploaded, attached to the task, and then written where the caret is. */
export function useWrittenFiles(task: Pick<SpaceTask, "id" | "space_id">, place: "description" | "comment", writing: Writing) {
  const draft = `task/${task.id}/${place}`;
  const { problem, rows } = useFilePicks(draft, undefined, { spaceId: task.space_id, conversationId: "" });
  const waiting = useFilesOf(draft);
  const attaching = useDoing();
  const { run } = attaching;
  /** The ones being attached, so one that finishes meanwhile doesn’t bring them along again. */
  const taken = useRef(new Set<string>());
  const latest = useRef(writing);
  useEffect(() => {
    latest.current = writing;
  });
  const ready = waiting.filter((file): file is DraftFile & { space: NonNullable<DraftFile["space"]> } => file.state === "ready" && Boolean(file.space));
  const ids = ready.map((file) => file.space.attachment.id).join(" ");
  const attach = () => {
    const files = ready.filter((file) => !taken.current.has(file.id));
    if (!files.length) return;
    for (const file of files) taken.current.add(file.id);
    void run("attach", async () => {
      await useTasks.getState().act(task.id, (api) => api.attach(task.space_id, task.id, files.map((file) => file.space.attachment.id)));
      const { byDraft, put } = useDraftFiles.getState();
      put(draft, (byDraft[draft] ?? []).filter((file) => !files.some((done) => done.id === file.id)));
      const words = files.map((file) => taskFileMarkdown({ id: file.space.attachment.id, name: file.name, image: isImageType(file.mime) })).join("\n\n");
      latest.current.change((now) => putBlock(now, words));
    }).then(() => {
      for (const file of files) taken.current.delete(file.id);
    });
  };
  const start = useRef(attach);
  useEffect(() => {
    start.current = attach;
  });
  // Once for each file that finishes, so a refusal waits for the person instead of asking again and again.
  useEffect(() => {
    if (ids) start.current();
  }, [ids]);
  return { draft, rows, waiting: waiting.length > 0, problem: problem ?? attaching.problem, onRetry: attaching.problem && ids ? attach : undefined };
}
