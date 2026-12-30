import {
  DropdownMenu,
  DropdownMenuContent,
  MenuCheckItem,
  MenuTrigger,
  type ActionBarItem,
  type IconSource,
} from "@misty/ui";

/** One choice of a list's filters, as an item of the bar beside its search. */
export function filterMenuItem<T extends string>({
  id,
  icon,
  label,
  value,
  options,
  priority,
  onChange,
}: {
  id: string;
  icon: IconSource;
  /** What it narrows, such as "Date filter". */
  label: string;
  value: T;
  options: ReadonlyArray<{ value: T; label: string }>;
  priority: number;
  onChange(value: T): void;
}): ActionBarItem {
  const shown = options.find((option) => option.value === value)?.label ?? value;
  const rows = options.map((option) => (
    <MenuCheckItem
      key={option.value}
      label={option.label}
      checked={option.value === value}
      closeOnSelect
      onCheckedChange={() => onChange(option.value)}
    />
  ));
  return {
    id,
    icon,
    label: `${label}: ${shown}`,
    priority,
    menu: rows,
    render: (mode) => (
      <DropdownMenu>
        <MenuTrigger
          icon={icon}
          label={mode === "icon" ? `${label}: ${shown}` : label}
          value={shown}
          iconOnly={mode === "icon"}
        />
        <DropdownMenuContent align="end" className="max-h-64 overflow-y-auto">
          {rows}
        </DropdownMenuContent>
      </DropdownMenu>
    ),
  };
}
