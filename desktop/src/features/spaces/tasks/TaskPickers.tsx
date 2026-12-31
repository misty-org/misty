import { Plus } from "lucide-react";
import { useState } from "react";
import {
  Command,
  CommandEmpty,
  CommandInput,
  CommandItem,
  CommandList,
  CommandSeparator,
  DatePickerMenu,
  Popover,
  PopoverContent,
  PopoverTrigger,
  TagDot,
  dayLabel,
  notify,
  tagToneName,
} from "@misty-ui/desktop";
import { tasksAPI } from "./tasksApi";
import { type TaskLabel } from "@misty/work/tasks/taskTypes";

const tagTones = [1, 2, 3, 4, 5, 6, 7];

export function TaskLabelPicker({
  spaceId,
  labels,
  picked,
  onToggle,
  onCreated,
  trigger,
}: {
  spaceId: string;
  labels: TaskLabel[];
  picked: string[];
  onToggle(labelId: string, on: boolean): void;
  onCreated(label: TaskLabel): void;
  trigger: React.ReactElement;
}) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [naming, setNaming] = useState<string | null>(null);
  const words = query.trim();
  const exact = labels.some((label) => label.name.toLowerCase() === words.toLowerCase());
  const create = async (tone: number) => {
    if (!naming) return;
    try {
      const made = await tasksAPI.createLabel(spaceId, naming, tone);
      onCreated(made);
      onToggle(made.id, true);
      setNaming(null);
      setQuery("");
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "The label couldn't be made.",
        tone: "error",
      });
    }
  };
  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        setOpen(next);
        if (!next) {
          setNaming(null);
          setQuery("");
        }
      }}
    >
      <PopoverTrigger asChild>{trigger}</PopoverTrigger>
      <PopoverContent kind="flush" size="sm" align="start">
        {naming ? (
          <Command label={`Color for ${naming}`} loop>
            <CommandList className="max-h-none p-1">
              {tagTones.map((tone) => (
                <CommandItem
                  key={tone}
                  value={String(tone)}
                  icon={<TagDot color={tone} label={tagToneName(tone)} />}
                  label={tagToneName(tone)}
                  onSelect={() => void create(tone)}
                />
              ))}
            </CommandList>
          </Command>
        ) : (
          <Command label="Labels" loop>
            <CommandInput
              value={query}
              onValueChange={setQuery}
              placeholder="Change labels…"
              aria-label="Change labels"
            />
            <CommandList className="max-h-none p-1">
              <CommandEmpty>No labels match</CommandEmpty>
              {labels.map((label) => {
                const on = picked.includes(label.id);
                return (
                  <CommandItem
                    key={label.id}
                    value={label.id}
                    keywords={[label.name, label.group ?? ""]}
                    icon={<TagDot color={label.tone} label={label.name} />}
                    label={label.name}
                    shortcut={label.group || undefined}
                    checked={on}
                    onSelect={() => onToggle(label.id, !on)}
                  />
                );
              })}
              {words && !exact ? (
                <>
                  <CommandSeparator />
                  <CommandItem
                    value={`create ${words}`}
                    keywords={[words]}
                    icon={Plus}
                    label={`Create “${words}”`}
                    onSelect={() => setNaming(words.slice(0, 40))}
                  />
                </>
              ) : null}
            </CommandList>
          </Command>
        )}
      </PopoverContent>
    </Popover>
  );
}

export function TaskDatePicker({
  label,
  placeholder,
  value,
  min,
  max,
  marked,
  footer,
  onChange,
  trigger,
}: {
  label: string;
  placeholder: string;
  value: string;
  min?: string;
  max?: string;
  marked?: string[];
  footer?: React.ReactNode;
  onChange(day: string): void;
  trigger: React.ReactElement;
}) {
  const [open, setOpen] = useState(false);
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>{trigger}</PopoverTrigger>
      <PopoverContent kind="flush" size="sm" align="start">
        <DatePickerMenu
          label={label}
          placeholder={placeholder}
          value={value}
          min={min}
          max={max}
          marked={marked}
          footer={footer}
          rangeNote={(day) =>
            min && day < min
              ? `${dayLabel(day)} is before the start date`
              : `${dayLabel(day)} is after the due date`
          }
          onChange={(day) => {
            onChange(day);
            setOpen(false);
          }}
        />
      </PopoverContent>
    </Popover>
  );
}
