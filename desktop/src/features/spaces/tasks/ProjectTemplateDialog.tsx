import { useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DropdownMenu,
  DropdownMenuContent,
  Field,
  FieldError,
  Input,
  MenuTrigger,
  PriorityMark,
  Surface,
  taskPriorityName,
} from "@misty/ui";
import { TaskTextEditor } from "./TaskTextEditor";
import { PriorityMenuItems } from "./TaskMenus";
import { ChipRow, ChipRows, FieldChip, LabelsChip, orderedFields } from "./TaskDraftChips";
import type { ProjectField, TaskLabel, TaskPriority, TaskTemplate } from "./task_types";

export function TemplateDialog({
  spaceId,
  start,
  fields,
  labels,
  onLabelMade,
  onSave,
  onClose,
}: {
  spaceId: string;
  start?: TaskTemplate;
  fields: ProjectField[];
  labels: TaskLabel[];
  onLabelMade(): void;
  onSave(template: Omit<TaskTemplate, "position">): Promise<unknown>;
  onClose(): void;
}) {
  const [name, setName] = useState(start?.name ?? "");
  const [title, setTitle] = useState(start?.title ?? "");
  const [description, setDescription] = useState(start?.description ?? "");
  const [priority, setPriority] = useState<TaskPriority>(start?.priority ?? "none");
  const [labelIds, setLabelIds] = useState<string[]>(start?.label_ids ?? []);
  const [values, setValues] = useState<Record<string, string>>(start?.fields ?? {});
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const shownFields = orderedFields(fields);

  const save = async () => {
    if (!name.trim() || busy) return;
    setBusy(true);
    setError("");
    try {
      await onSave({
        id: start?.id ?? "",
        name: name.trim(),
        title: title.trim(),
        description: description.trim(),
        priority,
        label_ids: labelIds,
        fields: Object.fromEntries(
          Object.entries(values).filter(
            ([id, value]) => value && shownFields.some((field) => field.id === id),
          ),
        ),
      });
      onClose();
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "The template couldn't be saved.");
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : onClose())}>
      <DialogContent size="lg">
        <DialogHeader>
          <DialogTitle>{start ? "Edit template" : "New template"}</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <Field label="Name">
            <Input
              autoFocus
              value={name}
              maxLength={40}
              placeholder="Bug report"
              onChange={(event) => setName(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") void save();
              }}
            />
          </Field>
          <div className="flex flex-col gap-2">
            <Input
              value={title}
              placeholder="Task title"
              aria-label="Task title"
              maxLength={240}
              onChange={(event) => setTitle(event.target.value)}
            />
            <Surface tone="none" edge="field" radius="lg" className="min-h-24 px-2.5 py-1.5">
              <TaskTextEditor
                spaceId={spaceId}
                markdown={start?.description ?? ""}
                editable
                size="task"
                label="Description"
                placeholder="Add a description for tasks made from this template…"
                onChange={setDescription}
              />
            </Surface>
          </div>
          <ChipRows>
            <ChipRow>
              <DropdownMenu key="priority">
                <MenuTrigger
                  size="sm"
                  variant="secondary"
                  chevron={false}
                  label="Priority"
                  icon={<PriorityMark priority={priority} bare />}
                  value={priority === "none" ? "Priority" : taskPriorityName(priority)}
                />
                <DropdownMenuContent align="start">
                  <PriorityMenuItems value={priority} onPick={setPriority} />
                </DropdownMenuContent>
              </DropdownMenu>
              <LabelsChip
                key="labels"
                spaceId={spaceId}
                labels={labels}
                picked={labelIds}
                onChange={setLabelIds}
                onLabelMade={onLabelMade}
              />
              {shownFields.map((field) => (
                <FieldChip
                  key={field.id}
                  field={field}
                  value={values[field.id] ?? ""}
                  onChange={(next) => setValues((previous) => ({ ...previous, [field.id]: next }))}
                />
              ))}
            </ChipRow>
          </ChipRows>
          <FieldError id="template-error" message={error || undefined} />
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={!name.trim() || busy} onClick={() => void save()}>
            Save
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
