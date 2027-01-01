import type { ReactNode } from "react";
import {
  ArrowDownWideNarrow,
  ArrowUpNarrowWide,
  ChartGantt,
  Kanban,
  List,
  SlidersHorizontal,
} from "lucide-react";
import {
  Button,
  ChoiceGroup,
  IconButton,
  OptionSelect,
  Popover,
  PopoverActions,
  PopoverBody,
  PopoverContent,
  PopoverTrigger,
  RowGroupLabel,
  RowGroupStack,
  SettingsRow,
  Switch,
  TogglePills,
} from "@misty-ui/desktop";
import {
  addedFacts,
  displayChanged,
  groupingNames,
  isScheduled,
  layoutNames,
  shownFacts,
  sortFields,
  sortFrom,
  type TaskAdded,
  type TaskDisplay,
  type TaskLayout,
  type TaskShown,
} from "@misty/core/tasks/taskDisplay";
import type { TaskSortField } from "@misty/core/tasks/taskView";
import { groupingFits } from "./useTaskPageGroups";
import type { TasksPageState } from "./useTasksPageState";

const layoutIcons: Record<TaskLayout, typeof List> = {
  list: List,
  board: Kanban,
  timeline: ChartGantt,
};
const optionsOf = <Value extends string>(names: Record<Value, string>) =>
  (Object.keys(names) as Value[]).map((value) => ({ value, label: names[value] }));
const layoutOptions = optionsOf(layoutNames).map((item) => ({
  ...item,
  icon: layoutIcons[item.value],
}));

const having = <Value,>(list: readonly Value[], value: Value, there: boolean) =>
  there ? [...list, value] : list.filter((item) => item !== value);

/** How the open list is laid out, grouped and ordered, and what its rows show. */
export function TaskDisplayMenu({
  s,
  finished,
}: {
  s: TasksPageState;
  /** Finished tasks can be listed among the rest. */
  finished: boolean;
}) {
  const { display, layout, updateDisplay: onChange, team, list, data } = s;
  const fields = s.setup?.fields ?? [];
  const setups = team ? data.setups.filter((item) => item.team_id === team.id) : data.setups;
  /** A fact is offered only where a task here can have it. */
  const has: Partial<Record<TaskShown, boolean>> = {
    team: !team,
    project: !list.project && s.placeProjects.length > 0,
    milestone: s.placeProjects.some((project) => project.milestones.length),
    cycle: !list.cycle && setups.some((item) => item.cycle_weeks),
    estimate: setups.some((item) => item.estimates),
  };
  const fits = (fact: TaskShown) => has[fact] ?? true;
  const sort = display.sort;
  const setSort = (next: typeof sort) => onChange({ sort: next });
  const scheduled = isScheduled(layout);
  const board = layout === "board";
  const facts = [...shownFacts, { value: "team" as const, label: "Team" }].filter(({ value }) =>
    fits(value),
  );
  const properties = [
    ...facts.map((item) => ({
      value: `shown:${item.value}`,
      label: item.label,
      on: !display.hidden.includes(item.value),
      set: (on: boolean) =>
        onChange({ hidden: having<TaskShown>(display.hidden, item.value, !on) }),
    })),
    ...addedFacts.map((item) => ({
      value: `added:${item.value}`,
      label: item.label,
      on: display.added.includes(item.value),
      set: (on: boolean) => onChange({ added: having<TaskAdded>(display.added, item.value, on) }),
    })),
    ...fields.map((field) => ({
      value: `field:${field.id}`,
      label: field.name,
      on: !display.hiddenFields.includes(field.id),
      set: (on: boolean) => onChange({ hiddenFields: having(display.hiddenFields, field.id, !on) }),
    })),
  ];
  const groupedBy = board && display.groupBy === "none" ? "status" : display.groupBy;
  const row = (label: string, control: ReactNode) => (
    <SettingsRow compact label={label}>
      {control}
    </SettingsRow>
  );
  const toggle = (label: string, checked: boolean, set: (on: boolean) => void) =>
    row(label, <Switch checked={checked} onCheckedChange={set} aria-label={label} />);
  const changed = displayChanged(display, s.list.startDisplay);
  return (
    <Popover open={s.displayOpen} onOpenChange={s.setDisplayOpen}>
      <PopoverTrigger asChild>
        <IconButton label="Display" shortcut="⇧V" variant={changed ? "secondary" : undefined}>
          <SlidersHorizontal />
        </IconButton>
      </PopoverTrigger>
      <PopoverContent
        aria-label="Display"
        size="lg"
        align="end"
        onOpenAutoFocus={(event) => {
          // On its first control the first Escape would only put away that control's tooltip.
          event.preventDefault();
          (event.currentTarget as HTMLElement).focus();
        }}
      >
        <PopoverBody>
          <RowGroupStack>
            <ChoiceGroup
              label="Layout"
              track="grid"
              value={layout}
              onChange={(next) => {
                s.setPicked([]);
                s.setAddingTo(null);
                onChange({ layout: next });
              }}
              options={layoutOptions}
            />
            <div className="grid min-w-0 gap-1">
              {scheduled ? null : (
                <>
                  {row(
                    "Grouping",
                    <OptionSelect
                      aria-label="Grouping"
                      value={groupedBy}
                      onValueChange={(value) =>
                        onChange({ groupBy: value as TaskDisplay["groupBy"] })
                      }
                      options={optionsOf(groupingNames).filter(
                        ({ value }) => groupingFits(value, s) && !(board && value === "none"),
                      )}
                    />,
                  )}
                  {groupedBy === "none"
                    ? null
                    : row(
                        "Sub-grouping",
                        <OptionSelect
                          aria-label="Sub-grouping"
                          value={display.subGroupBy === groupedBy ? "none" : display.subGroupBy}
                          onValueChange={(value) =>
                            onChange({ subGroupBy: value as TaskDisplay["subGroupBy"] })
                          }
                          options={optionsOf(groupingNames).filter(
                            ({ value }) => value !== groupedBy && groupingFits(value, s),
                          )}
                        />,
                      )}
                  {row(
                    "Ordering",
                    <span className="flex shrink-0 items-center gap-1">
                      {sort.field === "manual" ? null : (
                        <IconButton
                          label={sort.descending ? "Highest first" : "Lowest first"}
                          onClick={() => setSort({ ...sort, descending: !sort.descending })}
                        >
                          {sort.descending ? <ArrowDownWideNarrow /> : <ArrowUpNarrowWide />}
                        </IconButton>
                      )}
                      <OptionSelect
                        aria-label="Ordering"
                        value={sort.field}
                        options={sortFields.filter(
                          ({ value }) => value !== "estimate" || fits("estimate"),
                        )}
                        onValueChange={(field) => setSort(sortFrom(field as TaskSortField))}
                      />
                    </span>,
                  )}
                  {display.groupBy === "none" && !board
                    ? null
                    : toggle(
                        board ? "Show empty columns" : "Show empty groups",
                        display.showEmpty,
                        (showEmpty) => onChange({ showEmpty }),
                      )}
                  {finished && display.groupBy !== "status"
                    ? toggle("Show finished tasks", display.showFinished, (showFinished) =>
                        onChange({ showFinished }),
                      )
                    : null}
                </>
              )}
              {toggle("Show subtasks", display.includeSubtasks, (includeSubtasks) =>
                onChange({ includeSubtasks }),
              )}
            </div>
            {scheduled ? null : (
              <section className="grid min-w-0 gap-1.5">
                <RowGroupLabel title="Display properties" />
                <TogglePills
                  bare
                  label="Display properties"
                  options={properties}
                  selected={properties.filter((item) => item.on).map((item) => item.value)}
                  onToggle={(id, on) => properties.find((item) => item.value === id)?.set(on)}
                />
              </section>
            )}
          </RowGroupStack>
        </PopoverBody>
        {changed ? (
          <PopoverActions>
            <Button variant="quiet" size="sm" onClick={s.resetDisplay}>
              Reset
            </Button>
          </PopoverActions>
        ) : null}
      </PopoverContent>
    </Popover>
  );
}
