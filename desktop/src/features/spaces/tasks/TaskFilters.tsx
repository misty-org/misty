import {
  CalendarDays,
  CalendarRange,
  CircleUserRound,
  ListFilter,
  RotateCcw,
  SignalHigh,
  Tag,
} from "lucide-react";
import { useState } from "react";
import {
  DropdownMenu,
  DropdownMenuContent,
  MenuCheckItem,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuSubmenu,
  MenuTrigger,
  PriorityMark,
  TagDot,
  TaskStatusMark,
} from "@misty/ui";
import { TaskPersonFace, type TaskPeople } from "./TaskFace";
import { DateConditionDialog } from "./TaskDateFilterDialog";
import {
  conditionWords,
  filterOptionCount,
  filterOptions,
  filterSubjects,
  isDateSubject,
  operatorOf,
  operatorsFor,
  resetFilters,
  setOperator,
  subjectFilter,
  subjectName,
  type FilterOperator,
  type FilterOption,
} from "@misty/work/tasks/task_filters";
import {
  fieldSubject,
  filterCount,
  setSubject,
  toggleValue,
  type BaseSubject,
  type FilterSubject,
  type TaskFilter,
} from "@misty/work/tasks/task_view";
import type { ProjectField, SpaceTask, TaskLabel } from "@misty/work/tasks/task_types";

const subjectIcons: Record<BaseSubject, React.ComponentType> = {
  status: () => <TaskStatusMark status="in_progress" bare />,
  assignee: CircleUserRound,
  priority: SignalHigh,
  labels: Tag,
  start: CalendarRange,
  due: CalendarDays,
};

function optionIcon(option: FilterOption, people: TaskPeople) {
  if (option.status) return <TaskStatusMark status={option.status} bare />;
  if (option.priority) return <PriorityMark priority={option.priority} bare />;
  if (option.labelTone !== undefined)
    return <TagDot color={option.labelTone} label={option.label} />;
  if (option.userId !== undefined)
    return <TaskPersonFace userId={option.userId || undefined} people={people} size="glyph" />;
}

function SubjectItems({
  subject,
  filter,
  tasks,
  people,
  labels,
  me,
  fields,
  onFilter,
  onDates,
}: {
  subject: FilterSubject;
  filter: TaskFilter;
  tasks: SpaceTask[];
  people: TaskPeople;
  labels: TaskLabel[];
  me: string;
  fields: ProjectField[];
  onFilter(next: TaskFilter): void;
  onDates(subject: FilterSubject): void;
}) {
  const current = subjectFilter(filter, subject);
  const on = current.values.length > 0 || Boolean(current.condition);
  return (
    <>
      {on ? (
        <>
          <MenuRadioGroup
            value={operatorOf(current, fields)}
            onValueChange={(operator) =>
              onFilter(setOperator(filter, current, operator as FilterOperator))
            }
          >
            {operatorsFor(current, fields).map((operator) => (
              <MenuRadioItem key={operator.value} value={operator.value} label={operator.label} />
            ))}
          </MenuRadioGroup>
          <MenuSeparator />
        </>
      ) : null}
      {filterOptions(subject, { members: people.members, labels, me, fields }).map((option) => {
        const count = filterOptionCount(subject, option.value, tasks);
        return (
          <MenuCheckItem
            key={option.value}
            icon={optionIcon(option, people)}
            label={count === undefined ? option.label : `${option.label} ${count}`}
            checked={current.values.includes(option.value)}
            closeOnSelect={false}
            onCheckedChange={(on) =>
              onFilter(
                setSubject(filter, {
                  ...current,
                  values: toggleValue(current.values, option.value, on),
                }),
              )
            }
          />
        );
      })}
      {isDateSubject(subject, fields) ? (
        <>
          <MenuSeparator />
          {current.condition ? (
            <MenuCheckItem
              label={conditionWords(current.condition)}
              checked
              closeOnSelect={false}
              onCheckedChange={() =>
                onFilter(setSubject(filter, { ...current, condition: undefined }))
              }
            />
          ) : null}
          <MenuItem icon={CalendarDays} label="Pick days…" onSelect={() => onDates(subject)} />
        </>
      ) : null}
    </>
  );
}

export function TaskFilterMenu({
  filter,
  tasks,
  people,
  labels,
  me,
  fields = [],
  hideStatus,
  onFilter,
}: {
  filter: TaskFilter;
  tasks: SpaceTask[];
  people: TaskPeople;
  labels: TaskLabel[];
  me: string;
  fields?: ProjectField[];
  hideStatus?: boolean;
  onFilter(next: TaskFilter): void;
}) {
  const [dates, setDates] = useState<FilterSubject | null>(null);
  const count = filterCount(filter);
  return (
    <>
      <DropdownMenu>
        <MenuTrigger
          iconOnly
          icon={ListFilter}
          label={count ? `Filter, ${count} on` : "Filter"}
          shortcut="F"
          data-task-filter
          variant={count ? "secondary" : undefined}
        />
        <DropdownMenuContent align="end">
          {filterSubjects
            .filter((subject) => !(hideStatus && subject === "status"))
            .filter((subject) => subject !== "labels" || labels.length)
            .map((subject) => {
              const Icon = subjectIcons[subject];
              return (
                <MenuSubmenu key={subject} icon={<Icon />} label={subjectName(subject, fields)}>
                  <SubjectItems
                    subject={subject}
                    filter={filter}
                    tasks={tasks}
                    people={people}
                    labels={labels}
                    me={me}
                    fields={fields}
                    onFilter={onFilter}
                    onDates={setDates}
                  />
                </MenuSubmenu>
              );
            })}
          {fields.length ? <MenuSeparator /> : null}
          {fields.map((field) => (
            <MenuSubmenu key={field.id} label={field.name}>
              <SubjectItems
                subject={fieldSubject(field.id)}
                filter={filter}
                tasks={tasks}
                people={people}
                labels={labels}
                me={me}
                fields={fields}
                onFilter={onFilter}
                onDates={setDates}
              />
            </MenuSubmenu>
          ))}
          {count ? (
            <>
              <MenuSeparator />
              <MenuItem
                icon={RotateCcw}
                label="Reset filters"
                onSelect={() => onFilter(resetFilters(filter))}
              />
            </>
          ) : null}
        </DropdownMenuContent>
      </DropdownMenu>
      {dates ? (
        <DateConditionDialog
          title={subjectName(dates, fields)}
          start={subjectFilter(filter, dates).condition}
          onApply={(condition) => {
            onFilter(setSubject(filter, { ...subjectFilter(filter, dates), condition }));
          }}
          onClose={() => setDates(null)}
        />
      ) : null}
    </>
  );
}
