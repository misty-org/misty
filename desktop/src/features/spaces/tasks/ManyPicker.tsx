import { useState } from "react";
import {
  Command,
  CommandEmpty,
  CommandInput,
  CommandItem,
  CommandList,
  Popover,
  PopoverContent,
  PopoverTrigger,
  type SearchablePickerOption,
} from "@misty-ui/desktop";

/** Picks several of a list, one after another, while it stays open. */
export function ManyPicker({
  label,
  picked,
  options,
  searchLabel,
  emptyLabel,
  onChange,
  least = 0,
  trigger,
}: {
  label: string;
  picked: readonly string[];
  options: readonly SearchablePickerOption[];
  searchLabel: string;
  emptyLabel: string;
  onChange(picked: string[]): void;
  /** How many have to stay picked. */
  least?: number;
  trigger: React.ReactElement;
}) {
  const [open, setOpen] = useState(false);
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>{trigger}</PopoverTrigger>
      <PopoverContent kind="flush" size="sm" align="start">
        <Command label={label} loop>
          <CommandInput placeholder={searchLabel} aria-label={searchLabel} />
          <CommandList className="max-h-80 p-1">
            <CommandEmpty>{emptyLabel}</CommandEmpty>
            {options.map((option) => {
              const on = picked.includes(option.value);
              return (
                <CommandItem
                  key={option.value}
                  value={option.value}
                  keywords={[option.label]}
                  icon={option.icon}
                  label={option.label}
                  checked={on}
                  disabled={on && picked.length <= least}
                  onSelect={() =>
                    onChange(
                      on
                        ? picked.filter((item) => item !== option.value)
                        : [...picked, option.value],
                    )
                  }
                />
              );
            })}
          </CommandList>
        </Command>
      </PopoverContent>
    </Popover>
  );
}
