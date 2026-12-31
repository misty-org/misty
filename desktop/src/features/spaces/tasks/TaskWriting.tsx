import { useCallback, useEffect, useRef, useState } from "react";
import { Button, Text, Textarea } from "@misty-ui/desktop";
import type { UploadedTaskFile } from "@misty/work/tasks/taskWriting";
import { TaskTextEditor, type TaskEditorHandle } from "./TaskTextEditor";
import type { KnownTask } from "./taskEditorExtensions";

/** How long typing rests before it is saved. */
const saveDelay = 700;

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
  const typed = useRef<string | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const latest = useRef({ title, onSave });
  useEffect(() => {
    latest.current = { title, onSave };
  });
  const type = (next: string | null) => {
    typed.current = next;
    setDraft(next);
  };
  const store = useCallback(async () => {
    window.clearTimeout(timer.current);
    const next = typed.current?.replace(/\s+/g, " ").trim();
    if (next && next !== latest.current.title) await latest.current.onSave(next);
  }, []);
  const leave = () => {
    const words = typed.current;
    if (words === null) return;
    void store().then(
      () => {
        if (typed.current === words) type(null);
      },
      () => undefined,
    );
  };
  // Closing the task leaves the field without blurring it.
  useEffect(() => () => void store().catch(() => undefined), [store]);
  return (
    <Textarea
      ref={ref}
      variant="title"
      rows={1}
      value={draft ?? title}
      readOnly={!editable}
      maxLength={240}
      aria-label="Title"
      data-task-field="title"
      onChange={(event) => {
        type(event.target.value.replace(/\n/g, ""));
        window.clearTimeout(timer.current);
        timer.current = window.setTimeout(() => void store().catch(() => undefined), saveDelay);
      }}
      onBlur={leave}
      onKeyDown={(event) => {
        if (event.key === "Enter") {
          event.preventDefault();
          event.currentTarget.blur();
        } else if (event.key === "Escape") {
          event.preventDefault();
          window.clearTimeout(timer.current);
          type(null);
          event.currentTarget.blur();
        }
      }}
    />
  );
}

export function TaskDescription({
  spaceId,
  taskId,
  description,
  editable,
  onSave,
  onFiles,
  knownTasks,
  onOpenTask,
}: {
  spaceId: string;
  taskId: string;
  description: string;
  editable: boolean;
  onSave(description: string): Promise<unknown>;
  /** Left out where there is nowhere to put files. */
  onFiles?(files: File[]): Promise<UploadedTaskFile[]>;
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
    // What comes back can differ in the space around it, which is no reason to redraw the text.
    const changed = description.trim() !== lastSaved.current.trim();
    if (pending.current === null && !saving.current && changed) {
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
      <div className={editable ? "min-h-14" : undefined}>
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
            timer.current = window.setTimeout(() => void flush.current(), saveDelay);
          }}
        />
      </div>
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
