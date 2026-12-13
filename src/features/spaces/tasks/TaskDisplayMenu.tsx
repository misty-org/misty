import { CalendarDays, ChartGantt, Kanban, List, SlidersHorizontal } from "lucide-react";
import {
  Button,
  ChoiceGroup,
  ChoiceList,
  OptionSelect,
  Popover,
  PopoverActions,
  PopoverBody,
  PopoverContent,
  PopoverHeader,
  PopoverTrigger,
  RowGroupLabel,
  RowGroupSection,
  RowGroupStack,
  SettingsRow,
  SettingsSection,
  Switch,
  TogglePills,
  Tooltip,
  useTouch,
} from "@misty/ui";
import type { TaskDisplay, TaskLayout, TaskShown } from "./task_display";
import type { TaskSortField } from "./task_view";
import type { ProjectField } from "./task_types";

const sortFields: { value: TaskSortField; label: string }[] = [
  { value: "manual", label: "Manual" },
  { value: "created", label: "Created" },
  { value: "priority", label: "Priority" },
  { value: "due", label: "Due date" },
  { value: "title", label: "Title" },
  { value: "number", label: "Task number" },
];

const shown: { value: TaskShown; label: string }[] = [
  { value: "key", label: "Task keys" },
  { value: "assignee", label: "Assignees" },
  { value: "due", label: "Due dates" },
  { value: "labels", label: "Labels" },
  { value: "checklist", label: "Checklist progress" },
];

const layoutOptions: { value: TaskLayout; label: string; icon: typeof List }[] = [
  { value: "list", label: "List", icon: List },
  { value: "board", label: "Board", icon: Kanban },
  { value: "calendar", label: "Calendar", icon: CalendarDays },
  { value: "timeline", label: "Timeline", icon: ChartGantt },
];

export function TaskDisplayMenu({
  display,
  layout,
  fields,
  open,
  onOpenChange,
  onLayoutChange,
  onChange,
  onReset,
}: {
  display: TaskDisplay;
  layout: TaskLayout;
  fields: ProjectField[];
  open: boolean;
  onOpenChange(open: boolean): void;
  onLayoutChange?(layout: TaskLayout): void;
  onChange(change: Partial<TaskDisplay>): void;
  onReset(): void;
}) {
  const touch = useTouch();
  const sort = display.sort;
  const setSort = (next: typeof sort) => onChange({ sort: next });
  const scheduled = layout === "calendar" || layout === "timeline";
  const propertyOptions = [
    ...shown.map((item) => ({ value: `built:${item.value}`, label: item.label })),
    ...fields.map((field) => ({ value: `field:${field.id}`, label: field.name })),
  ];
  const selectedProperties = [
    ...shown
      .filter((item) => !display.hidden.includes(item.value))
      .map((item) => `built:${item.value}`),
    ...fields
      .filter((field) => !display.hiddenFields.includes(field.id))
      .map((field) => `field:${field.id}`),
  ];
  return (
    <Popover open={open} onOpenChange={onOpenChange}>
      <Tooltip content="View" shortcut="⇧V">
        <PopoverTrigger asChild>
          <Button variant="secondary" icon={SlidersHorizontal}>
            View
          </Button>
        </PopoverTrigger>
      </Tooltip>
      <PopoverContent size="lg" align="end">
        <PopoverHeader title="View" />
        <PopoverBody>
          <RowGroupStack>
            {onLayoutChange ? (
              touch ? (
                <section aria-label="Layout" className="grid min-w-0 gap-1.5">
                  <RowGroupLabel title="Layout" />
                  <ChoiceList
                    label="Layout"
                    className="grid-cols-2"
                    selected={[layout]}
                    options={layoutOptions}
                    onSelect={(next) => onLayoutChange(next as TaskLayout)}
                  />
                </section>
              ) : (
                <RowGroupSection title="Layout">
                  <div className="p-1">
                    <ChoiceGroup
                      label="Layout"
                      size="sm"
                      fill
                      value={layout}
                      onChange={onLayoutChange}
                      options={layoutOptions}
                    />
                  </div>
                </RowGroupSection>
              )
            ) : null}
            <SettingsSection>
              <SettingsRow compact label="Include subtasks">
                <Switch
                  checked={display.includeSubtasks}
                  onCheckedChange={(includeSubtasks) => onChange({ includeSubtasks })}
                  aria-label="Include subtasks"
                />
              </SettingsRow>
              {layout !== "list" ? null : (
                <SettingsRow compact label="Group by">
                  <OptionSelect
                    value={display.groupBy}
                    onValueChange={(value) =>
                      onChange({ groupBy: value as TaskDisplay["groupBy"] })
                    }
                    options={[
                      { value: "status", label: "Status" },
                      { value: "due", label: "Due date" },
                      { value: "project", label: "Project" },
                    ]}
                  />
                </SettingsRow>
              )}
              {scheduled ? null : (
                <>
                  <SettingsRow compact label="Sort by">
                    <OptionSelect
                      value={sort.field}
                      options={sortFields}
                      onValueChange={(field) =>
                        setSort({ field: field as TaskSortField, descending: field === "priority" })
                      }
                    />
                  </SettingsRow>
                  <SettingsRow compact label="Order" disabled={sort.field === "manual"}>
                    <ChoiceGroup
                      label="Order"
                      size="sm"
                      value={sort.descending ? "down" : "up"}
                      disabled={sort.field === "manual"}
                      onChange={(value) => setSort({ ...sort, descending: value === "down" })}
                      options={[
                        { value: "up", label: "Ascending" },
                        { value: "down", label: "Descending" },
                      ]}
                    />
                  </SettingsRow>
                </>
              )}
              {scheduled ? (
                <SettingsRow compact label="First day of the week">
                  <OptionSelect
                    value={String(display.weekStart)}
                    options={[
                      { value: "0", label: "Sunday" },
                      { value: "1", label: "Monday" },
                      { value: "6", label: "Saturday" },
                    ]}
                    onValueChange={(value) => onChange({ weekStart: Number(value) as 0 | 1 | 6 })}
                  />
                </SettingsRow>
              ) : null}
              {layout === "calendar" ? (
                <>
                  <SettingsRow compact label="Wrap task titles">
                    <Switch
                      checked={display.wrapTitles}
                      onCheckedChange={(wrapTitles) => onChange({ wrapTitles })}
                      aria-label="Wrap task titles"
                    />
                  </SettingsRow>
                  <SettingsRow compact label="Show all tasks per day">
                    <Switch
                      checked={display.showAllPerDay}
                      onCheckedChange={(showAllPerDay) => onChange({ showAllPerDay })}
                      aria-label="Show all tasks per day"
                    />
                  </SettingsRow>
                </>
              ) : null}
            </SettingsSection>
            {scheduled ? null : (
              <RowGroupSection title={layout === "board" ? "Show on cards" : "Show on rows"}>
                <div className="p-1">
                  <TogglePills
                    label={layout === "board" ? "Show on cards" : "Show on rows"}
                    options={propertyOptions}
                    selected={selectedProperties}
                    onToggle={(id, on) => {
                      if (id.startsWith("built:")) {
                        const key = id.slice(6) as TaskShown;
                        onChange({
                          hidden: on
                            ? display.hidden.filter((value) => value !== key)
                            : [...display.hidden, key],
                        });
                      } else {
                        const fieldId = id.slice(6);
                        onChange({
                          hiddenFields: on
                            ? display.hiddenFields.filter((value) => value !== fieldId)
                            : [...display.hiddenFields, fieldId],
                        });
                      }
                    }}
                  />
                </div>
              </RowGroupSection>
            )}
          </RowGroupStack>
        </PopoverBody>
        <PopoverActions>
          <Button variant="quiet" size="sm" onClick={onReset}>
            Reset
          </Button>
        </PopoverActions>
      </PopoverContent>
    </Popover>
  );
}
