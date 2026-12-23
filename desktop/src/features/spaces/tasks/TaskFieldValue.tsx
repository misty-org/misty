import { Calendar, CheckSquare, Hash, List, SquareChevronDown, Type } from "lucide-react";
import { useState } from "react";
import {
  Button,
  Checkbox,
  Command,
  CommandInput,
  CommandItem,
  CommandList,
  CommandSeparator,
  Input,
  Popover,
  PopoverActions,
  PopoverBody,
  PopoverContent,
  PopoverHeader,
  PopoverTrigger,
  SearchablePicker,
} from "@misty/ui";
import { TaskDatePicker } from "./TaskPickers";
import { offeredOptions, picks, toggledPick, typedValue } from "@misty/work/tasks/task_fields";
import type { FieldKind, ProjectField } from "@misty/work/tasks/task_types";

export const fieldIcons: Record<FieldKind, typeof Type> = {
  text: Type,
  number: Hash,
  date: Calendar,
  select: SquareChevronDown,
  multiselect: List,
  checkbox: CheckSquare,
};

function TextFieldEditor({
  field,
  value,
  onChange,
  trigger,
}: {
  field: ProjectField;
  value: string;
  onChange(value: string): void;
  trigger: React.ReactElement;
}) {
  const [open, setOpen] = useState(false);
  const [draft, setDraft] = useState(value);
  const save = () => {
    const next = typedValue(field, draft);
    if (next === undefined) return;
    if (next !== value) onChange(next);
    setOpen(false);
  };
  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        if (next) setDraft(value);
        else if (open) save();
        setOpen(next);
      }}
    >
      <PopoverTrigger asChild>{trigger}</PopoverTrigger>
      <PopoverContent align="start" size="sm">
        <PopoverHeader title={field.name} close={false} />
        <PopoverBody>
          <Input
            autoFocus
            inputMode={field.kind === "number" ? "decimal" : undefined}
            value={draft}
            placeholder={field.default_value || undefined}
            onChange={(event) => setDraft(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter") save();
              if (event.key === "Escape") {
                event.preventDefault();
                setDraft(value);
                setOpen(false);
              }
            }}
          />
        </PopoverBody>
        <PopoverActions>
          <Button variant="secondary" size="sm" onClick={save}>
            Save
          </Button>
        </PopoverActions>
      </PopoverContent>
    </Popover>
  );
}

function MultiFieldEditor({
  field,
  value,
  onChange,
  trigger,
}: {
  field: ProjectField;
  value: string;
  onChange(value: string): void;
  trigger: React.ReactElement;
}) {
  const picked = picks(value);
  const offered = offeredOptions(field, value);
  const toggle = (option: string) => {
    const next = toggledPick(field, value, option);
    if (next !== undefined) onChange(next);
  };
  return (
    <Popover>
      <PopoverTrigger asChild>{trigger}</PopoverTrigger>
      <PopoverContent kind="flush" size="sm" align="start">
        <Command label={field.name} loop>
          <CommandInput placeholder={`${field.name}…`} aria-label={field.name} />
          <CommandList className="max-h-none p-1">
            {offered.map((option) => (
              <CommandItem
                key={option}
                value={option}
                label={option}
                checked={picked.includes(option)}
                onSelect={() => toggle(option)}
              />
            ))}
            {picked.length && !field.required ? (
              <>
                <CommandSeparator />
                <CommandItem value="clear" label="Clear" onSelect={() => onChange("")} />
              </>
            ) : null}
          </CommandList>
        </Command>
      </PopoverContent>
    </Popover>
  );
}

export function TaskFieldValue({
  field,
  value,
  onChange,
  trigger,
}: {
  field: ProjectField;
  value: string | undefined;
  onChange(value: string): void;
  trigger: React.ReactElement;
}) {
  const current = value ?? "";
  switch (field.kind) {
    case "checkbox":
      return (
        <Checkbox
          checked={current === "true"}
          aria-label={field.name}
          onCheckedChange={(on) => onChange(on ? "true" : field.required ? "false" : "")}
        />
      );
    case "date":
      return (
        <TaskDatePicker
          label={field.name}
          placeholder={`Set ${field.name.toLowerCase()}…`}
          value={current}
          onChange={(day) => {
            if (!day && field.required) return;
            onChange(day);
          }}
          trigger={trigger}
        />
      );
    case "select":
      return (
        <SearchablePicker
          label={field.name}
          value={current}
          options={[
            ...offeredOptions(field, current).map((option) => ({ value: option, label: option })),
            ...(current && !field.required ? [{ value: "", label: "Clear" }] : []),
          ]}
          searchLabel={`${field.name}…`}
          emptyLabel="Nothing matches"
          onPick={onChange}
          trigger={trigger}
        />
      );
    case "multiselect":
      return (
        <MultiFieldEditor field={field} value={current} onChange={onChange} trigger={trigger} />
      );
    default:
      return (
        <TextFieldEditor field={field} value={current} onChange={onChange} trigger={trigger} />
      );
  }
}
