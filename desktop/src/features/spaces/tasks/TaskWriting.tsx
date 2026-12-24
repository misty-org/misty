import { useEffect, useRef, useState } from "react";
import { Button, Surface, Text, Textarea } from "@misty/ui";
import type { UploadedTaskFile } from "@misty/work/tasks/task_writing";
import { TaskTextEditor, type TaskEditorHandle } from "./TaskTextEditor";
import type { KnownTask } from "./task_editor_extensions";

export function TaskTitleField({
  title,
  editable,
  onSave,
  ref,
}: {
  title: string;
  editable: boolean;
  onSave(title: string): Promise<unknown>;
  ref?: React.Ref<HTMLTextAreaElement>;
}) {
  const [draft, setDraft] = useState<string | null>(null);
  const shown = draft ?? title;
  const commit = () => {
    if (draft === null) return;
    const next = draft.replace(/\s+/g, " ").trim();
    if (!next || next === title) {
      setDraft(null);
      return;
    }
    void onSave(next).then(
      () => setDraft(null),
      () => setDraft(next),
    );
  };
  return (
    <Textarea
      ref={ref}
      variant="title"
      rows={1}
      value={shown}
      readOnly={!editable}
      maxLength={240}
      aria-label="Title"
      data-task-field="title"
      onChange={(event) => setDraft(event.target.value.replace(/\n/g, ""))}
      onBlur={commit}
      onKeyDown={(event) => {
        if (event.key === "Enter") {
          event.preventDefault();
          event.currentTarget.blur();
        } else if (event.key === "Escape") {
          event.preventDefault();
          setDraft(null);
          event.currentTarget.blur();
        }
      }}
    />
  );
}

const saveDelay = 700;

export function TaskDescription({
  spaceId,
  taskId,
  description,
  editable,
  delay = saveDelay,
  onSave,
  onFiles,
  knownTasks,
  onOpenTask,
}: {
  spaceId: string;
  taskId: string;
  description: string;
  editable: boolean;
  /** How long typing rests before it is handed to `onSave`. */
  delay?: number;
  onSave(description: string): Promise<unknown>;
  onFiles(files: File[]): Promise<UploadedTaskFile[]>;
  knownTasks(): Map<string, KnownTask>;
  onOpenTask(task: KnownTask): void;
}) {
  const editor = useRef<TaskEditorHandle>(null);
  const pending = useRef<string | null>(null);
  const saving = useRef(false);
  const timer = useRef<number | undefined>(undefined);
  const lastSaved = useRef(description);
  const [failed, setFailed] = useState(false);
  const save = useRef(onSave);
  useEffect(() => {
    save.current = onSave;
  });

  const flush = useRef(async () => {
    if (saving.current || pending.current === null) return;
    const next = pending.current;
    pending.current = null;
    saving.current = true;
    let ok = true;
    try {
      await save.current(next);
      lastSaved.current = next;
      setFailed(false);
    } catch {
      ok = false;
      if (pending.current === null) pending.current = next;
      setFailed(true);
    } finally {
      saving.current = false;
    }
    if (ok && pending.current !== null) void flush.current();
  });

  useEffect(() => {
    if (pending.current === null && !saving.current && description !== lastSaved.current) {
      lastSaved.current = description;
      editor.current?.setMarkdown(description);
    }
  }, [description]);

  useEffect(
    () => () => {
      window.clearTimeout(timer.current);
      if (pending.current !== null) void flush.current();
    },
    [],
  );

  return (
    <div className="flex flex-col gap-1" data-task-field="description">
      <Surface
        tone="none"
        edge={editable ? "hairline" : "none"}
        radius="lg"
        className={editable ? "min-h-20 px-3 py-2" : undefined}
      >
        <TaskTextEditor
          ref={editor}
          key={taskId}
          spaceId={spaceId}
          markdown={description}
          editable={editable}
          size="task"
          label="Description"
          placeholder={editable ? "Add a description…" : undefined}
          onFiles={onFiles}
          knownTasks={knownTasks}
          onOpenTask={onOpenTask}
          onChange={(markdown) => {
            pending.current = markdown;
            window.clearTimeout(timer.current);
            timer.current = window.setTimeout(() => void flush.current(), delay);
          }}
        />
      </Surface>
      {failed ? (
        <div className="flex items-center gap-2">
          <Text size="meta" tone="danger">
            The description didn't save.
          </Text>
          <Button
            variant="quiet"
            size="sm"
            onClick={() => {
              setFailed(false);
              void flush.current();
            }}
          >
            Try again
          </Button>
        </div>
      ) : null}
    </div>
  );
}
