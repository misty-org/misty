import type { ReactElement, ReactNode } from "react";
import { Button, SidewaysScroll, TagDots, useTouch } from "@misty/ui";
import { Tag } from "lucide-react";
import { TaskLabelPicker } from "./TaskPickers";
import { fieldIcons, fieldWords, TaskFieldValue } from "./TaskFieldValue";
import type { ProjectField, TaskLabel } from "./task_types";

export function ChipRows({ children }: { children: ReactNode }) {
  return <div className="flex min-w-0 flex-col gap-2">{children}</div>;
}

export function ChipRow({ children }: { children: ReactNode }) {
  const touch = useTouch();
  if (touch) return <div className="flex min-w-0 flex-wrap gap-2">{children}</div>;
  return (
    <SidewaysScroll fade className="gap-2">
      {children}
    </SidewaysScroll>
  );
}

export function orderedFields(fields: ProjectField[] | undefined) {
  return [...(fields ?? [])].sort(
    (a, b) => Number(b.required) - Number(a.required) || a.position - b.position,
  );
}

export function LabelsChip({
  spaceId,
  labels,
  picked,
  onChange,
  onLabelMade,
}: {
  spaceId: string;
  labels: TaskLabel[];
  picked: string[];
  onChange(ids: string[]): void;
  onLabelMade(): void;
}) {
  const shown = picked
    .map((id) => labels.find((label) => label.id === id))
    .filter((label): label is TaskLabel => Boolean(label));
  return (
    <TaskLabelPicker
      spaceId={spaceId}
      labels={labels}
      picked={picked}
      onCreated={onLabelMade}
      onToggle={(id, on) => onChange(on ? [...picked, id] : picked.filter((item) => item !== id))}
      trigger={
        <Button
          variant="secondary"
          size="sm"
          icon={
            shown.length ? (
              <TagDots tags={shown.map((label) => ({ name: label.name, color: label.tone }))} />
            ) : (
              Tag
            )
          }
        >
          {shown.length === 1 ? shown[0].name : shown.length ? `${shown.length} labels` : "Labels"}
        </Button>
      }
    />
  );
}

export function FieldChip({
  field,
  value,
  onChange,
}: {
  field: ProjectField;
  value: string;
  onChange(value: string): void;
}): ReactElement {
  const Icon = fieldIcons[field.kind];
  if (field.kind === "checkbox")
    return (
      <Button
        variant="secondary"
        size="sm"
        icon={Icon}
        aria-pressed={value === "true"}
        onClick={() => onChange(value === "true" ? "" : "true")}
      >
        {field.name}
      </Button>
    );
  return (
    <TaskFieldValue
      field={{ ...field, required: false }}
      value={value}
      onChange={onChange}
      trigger={
        <Button variant="secondary" size="sm" icon={Icon} aria-label={field.name}>
          {value ? fieldWords(field, value) : field.name}
        </Button>
      }
    />
  );
}
