import { CalendarDays, Search, X } from "lucide-react";
import { useState } from "react";
import {
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  CommandSeparator,
  Popover,
  PopoverContent,
} from "@misty-ui/desktop";
import type { TaskPeople } from "./TaskFace";
import { DateCondition } from "./TaskDateCondition";
import { optionIcon, subjectIcon } from "./TaskIcons";
import {
  choicePicked,
  conditionWords,
  filterOptionCount,
  filterOptions,
  filterSubjects,
  filterWords,
  isDateSubject,
  operatorOf,
  operatorsFor,
  setChoice,
  setOperator,
  subjectFilter,
  subjectName,
  type FilterFrom,
  type FilterOption,
} from "@misty/core/tasks/taskFilters";
import {
  fieldSubject,
  setSubject,
  type FilterSubject,
  type TaskFilter,
} from "@misty/core/tasks/taskView";
import type { TeamSetup, SpaceTask } from "@misty/core/tasks/taskTypes";

export interface TaskFilterProps {
  filter: TaskFilter;
  /** What the choices are made from. */
  from: FilterFrom;
  /** The tasks there are to narrow, which the choices are counted in. */
  tasks: readonly SpaceTask[];
  people: TaskPeople;
  setups: readonly TeamSetup[];
  onFilter(next: TaskFilter): void;
}

/** The facts there is something to narrow by. */
const offered = (from: FilterFrom): FilterSubject[] => [
  ...filterSubjects.filter((subject) => filterOptions(subject, from).length),
  ...(from.fields ?? []).map((field) => fieldSubject(field.id)),
];

/**
 * Everything a list can be narrowed to, in one search: "hi" finds High priority as well as a label
 * or a person of that name. Without a word it lists the facts, and each opens its choices.
 */
export function TaskFilterMenu({
  subject: only,
  open,
  onOpenChange,
  onSearch,
  align = "start",
  trigger,
  ...props
}: TaskFilterProps & {
  /** Opens at one fact's choices and stays there, with how it matches and a way to let it go. */
  subject?: FilterSubject;
  open?: boolean;
  onOpenChange?(open: boolean): void;
  /** Looks for what was typed in the tasks themselves. */
  onSearch?(words: string): void;
  align?: "start" | "end";
  /** A `MenuTrigger` that opens a popover. */
  trigger: React.ReactElement;
}) {
  const [ownOpen, setOwnOpen] = useState(false);
  const change = (next: boolean) => {
    setOwnOpen(next);
    onOpenChange?.(next);
  };
  return (
    <Popover open={open ?? ownOpen} onOpenChange={change}>
      {trigger}
      <PopoverContent kind="flush" align={align}>
        <FilterChoices
          {...props}
          only={only}
          onSearch={
            onSearch &&
            ((words) => {
              change(false);
              onSearch(words);
            })
          }
        />
      </PopoverContent>
    </Popover>
  );
}

function FilterChoices({
  filter,
  from,
  tasks,
  people,
  setups,
  only,
  onFilter,
  onSearch,
}: TaskFilterProps & { only?: FilterSubject; onSearch?(words: string): void }) {
  const fields = from.fields ?? [];
  const [opened, setOpened] = useState<FilterSubject | null>(only ?? null);
  const [dating, setDating] = useState(false);
  const [query, setQuery] = useState("");
  const words = query.trim();
  const go = (next: FilterSubject | null) => {
    setOpened(next);
    setQuery("");
  };
  const choice = (subject: FilterSubject, option: FilterOption, named = false) => {
    const count = filterOptionCount(subject, option.value, tasks);
    const on = choicePicked(subjectFilter(filter, subject), option.value);
    return (
      <CommandItem
        key={`${subject} ${option.value}`}
        value={`${subject} ${option.value}`}
        keywords={[option.label, ...(named ? [subjectName(subject, fields)] : [])]}
        icon={optionIcon(option, people, setups, from.projects)}
        label={named ? `${subjectName(subject, fields)}: ${option.label}` : option.label}
        shortcut={count || undefined}
        checked={on}
        onSelect={() => onFilter(setChoice(filter, subject, option.value, !on))}
      />
    );
  };

  if (opened && dating) {
    const current = subjectFilter(filter, opened);
    return (
      <DateCondition
        value={current.condition}
        onChange={(condition) => onFilter(setSubject(filter, { ...current, condition }))}
        onBack={() => setDating(false)}
      />
    );
  }
  if (opened) {
    const name = subjectName(opened, fields);
    const current = subjectFilter(filter, opened);
    return (
      <Command key={opened} label={name}>
        <CommandInput
          autoFocus
          value={query}
          onValueChange={setQuery}
          placeholder={`${name}…`}
          aria-label={name}
          onKeyDown={(event) => {
            if (event.key !== "Backspace" || query || only) return;
            event.preventDefault();
            go(null);
          }}
        />
        <CommandList>
          <CommandEmpty>Nothing matches</CommandEmpty>
          <CommandGroup>
            {filterOptions(opened, from).map((option) => choice(opened, option))}
          </CommandGroup>
          {isDateSubject(opened, fields) ? (
            <>
              <CommandSeparator />
              <CommandGroup>
                <CommandItem
                  value="days"
                  keywords={["Pick days", "date", "before", "after", "between"]}
                  icon={CalendarDays}
                  label={current.condition ? conditionWords(current.condition) : "Pick days"}
                  checked={Boolean(current.condition)}
                  onSelect={() => setDating(true)}
                />
              </CommandGroup>
            </>
          ) : null}
          {only ? (
            <>
              <CommandSeparator />
              <CommandGroup>
                {operatorsFor(current, fields).map((operator) => (
                  <CommandItem
                    key={operator.value}
                    value={`matches ${operator.value}`}
                    keywords={[operator.label]}
                    label={`${name} ${operator.label}`}
                    checked={operator.value === operatorOf(current, fields)}
                    onSelect={() => onFilter(setOperator(filter, current, operator.value))}
                  />
                ))}
              </CommandGroup>
              <CommandSeparator />
              <CommandGroup>
                <CommandItem
                  value="remove"
                  keywords={["Remove filter", "clear"]}
                  icon={X}
                  label="Remove filter"
                  onSelect={() =>
                    onFilter(setSubject(filter, { ...current, values: [], condition: undefined }))
                  }
                />
              </CommandGroup>
            </>
          ) : null}
        </CommandList>
      </Command>
    );
  }
  return (
    <Command label="Filter">
      <CommandInput
        autoFocus
        value={query}
        onValueChange={setQuery}
        placeholder="Filter by…"
        aria-label="Filter by"
      />
      <CommandList>
        <CommandEmpty>Nothing matches</CommandEmpty>
        <CommandGroup>
          {offered(from).map((subject) => (
            <CommandItem
              key={subject}
              value={subject}
              keywords={[subjectName(subject, fields)]}
              icon={subjectIcon(subject, fields)}
              label={subjectName(subject, fields)}
              shortcut={filterWords(subjectFilter(filter, subject), from) || undefined}
              onSelect={() => go(subject)}
            />
          ))}
        </CommandGroup>
        {words ? (
          <CommandGroup>
            {offered(from).flatMap((subject) =>
              filterOptions(subject, from).map((option) => choice(subject, option, true)),
            )}
            {onSearch ? (
              <CommandItem
                value="search"
                keywords={[words]}
                icon={Search}
                label={`Search for “${words}”`}
                onSelect={() => onSearch(words)}
              />
            ) : null}
          </CommandGroup>
        ) : null}
      </CommandList>
    </Command>
  );
}
