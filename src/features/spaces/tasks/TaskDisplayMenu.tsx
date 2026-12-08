import { CalendarDays, ChartGantt, Kanban, List, SlidersHorizontal } from "lucide-react";
import {
  Button,
  ChoiceGroup,
  OptionSelect,
  Popover,
  PopoverActions,
  PopoverBody,
  PopoverContent,
  PopoverHeader,
  PopoverTrigger,
  IconButton,
  SettingsRow,
  SettingsSection,
  RowGroupStack,
  Switch,
} from "@misty/ui";
import type { TaskDisplay, TaskLayout, TaskShown } from "./task_display";
import type { TaskSortField } from "./task_view";
import type { ProjectField } from "./task_types";

type LayoutChoice = { value: TaskLayout; label: string; icon: typeof List };

const taskLayouts: LayoutChoice[] = [
  { value: "list", label: "List", icon: List },
  { value: "board", label: "Board", icon: Kanban },
];

const scheduleLayouts: LayoutChoice[] = [
  { value: "calendar", label: "Calendar", icon: CalendarDays },
  { value: "timeline", label: "Timeline", icon: ChartGantt },
];

export function layoutChoices(layout: TaskLayout) {
  return layout === "calendar" || layout === "timeline" ? scheduleLayouts : taskLayouts;
}

export function layoutChange(layout: TaskLayout): Partial<TaskDisplay> {
  return layout === "calendar" || layout === "timeline"
    ? { scheduleLayout: layout }
    : { layout };
}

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

export function TaskDisplayMenu({
  display,
  layout,
  backlog,
  fields,
  open,
  onOpenChange,
  onChange,
  onReset,
}: {
  display: TaskDisplay;
  layout: TaskLayout;
  backlog: boolean;
  fields: ProjectField[];
  open: boolean;
  onOpenChange(open: boolean): void;
  onChange(change: Partial<TaskDisplay>): void;
  onReset(): void;
}) {
  const sort = backlog ? display.backlogSort : display.sort;
  const setSort = (next: typeof sort) => onChange(backlog ? { backlogSort: next } : { sort: next });
  const scheduled = layout === "calendar" || layout === "timeline";
  return (
    <Popover open={open} onOpenChange={onOpenChange}>
      <PopoverTrigger asChild>
        <IconButton label="Display" shortcut="⇧V">
          <SlidersHorizontal />
        </IconButton>
      </PopoverTrigger>
      <PopoverContent size="lg" align="end">
        <PopoverHeader title="Display" />
        <PopoverBody>
          <RowGroupStack>
            {backlog ? null : (
              <ChoiceGroup
                label="Layout"
                fill
                value={layout}
                onChange={(next) => onChange(layoutChange(next))}
                options={layoutChoices(layout).map((choice) => ({
                  value: choice.value,
                  label: choice.label,
                  icon: choice.icon,
                }))}
              />
            )}
            <SettingsSection>
              <SettingsRow label="Include subtasks">
                <Switch
                  checked={display.includeSubtasks}
                  onCheckedChange={(includeSubtasks) => onChange({ includeSubtasks })}
                  aria-label="Include subtasks"
                />
              </SettingsRow>
              {backlog || layout !== "list" ? null : (
                <SettingsRow label="Group by">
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
                  <SettingsRow label="Sort by">
                    <OptionSelect
                      value={sort.field}
                      options={sortFields}
                      onValueChange={(field) =>
                        setSort({ field: field as TaskSortField, descending: field === "priority" })
                      }
                    />
                  </SettingsRow>
                  <SettingsRow label="Order" disabled={sort.field === "manual"}>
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
                <SettingsRow label="First day of the week">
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
                  <SettingsRow label="Wrap task titles">
                    <Switch
                      checked={display.wrapTitles}
                      onCheckedChange={(wrapTitles) => onChange({ wrapTitles })}
                      aria-label="Wrap task titles"
                    />
                  </SettingsRow>
                  <SettingsRow label="Show all tasks per day">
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
              <SettingsSection
                title={layout === "board" ? "Show on cards" : "Show on rows"}
              >
                {shown.map((item) => (
                  <SettingsRow key={item.value} label={item.label}>
                    <Switch
                      checked={!display.hidden.includes(item.value)}
                      aria-label={item.label}
                      onCheckedChange={(on) =>
                        onChange({
                          hidden: on
                            ? display.hidden.filter((value) => value !== item.value)
                            : [...display.hidden, item.value],
                        })
                      }
                    />
                  </SettingsRow>
                ))}
                {fields.map((field) => (
                  <SettingsRow key={field.id} label={field.name}>
                    <Switch
                      checked={!display.hiddenFields.includes(field.id)}
                      aria-label={field.name}
                      onCheckedChange={(on) =>
                        onChange({
                          hiddenFields: on
                            ? display.hiddenFields.filter((value) => value !== field.id)
                            : [...display.hiddenFields, field.id],
                        })
                      }
                    />
                  </SettingsRow>
                ))}
              </SettingsSection>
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
