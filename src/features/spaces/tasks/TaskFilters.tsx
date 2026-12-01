import { CalendarDays, CalendarRange, CircleUserRound, ListFilter, SignalHigh, Tag } from "lucide-react";
import { useState } from "react";
import {
  Button,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  FilterBar,
  FilterChip,
  MenuCheckItem,
  MenuItem,
  MenuSeparator,
  MenuSubmenu,
  MenuTrigger,
  MonthGrid,
  PriorityMark,
  TagDot,
  TaskStatusMark,
  dayLabel,
  dayString,
  taskPriorities,
  taskPriorityName,
  taskStatuses,
  taskStatusName,
} from "@misty/ui";
import { PersonOrAgentFace, type TaskPeople } from "./TaskFace";
import {
  assigneeKey,
  fieldSubject,
  filterCount,
  setSubject,
  subjectField,
  toggleValue,
  type BaseSubject,
  type DateCondition,
  type FilterSubject,
  type SubjectFilter,
  type TaskFilter,
} from "./task_view";
import { picks } from "./TaskFieldValue";
import type { ProjectField, SpaceTask, TaskLabel } from "./task_types";

interface Option {
  value: string;
  label: string;
  icon?: React.ReactElement;
}

const subjectNames: Record<BaseSubject, string> = {
  status: "Status",
  assignee: "Assignee",
  priority: "Priority",
  labels: "Labels",
  start: "Start date",
  due: "Due date",
};

const subjectIcons: Record<BaseSubject, React.ComponentType> = {
  status: () => <TaskStatusMark status="in_progress" bare />,
  assignee: CircleUserRound,
  priority: SignalHigh,
  labels: Tag,
  start: CalendarRange,
  due: CalendarDays,
};

function fieldOf(subject: FilterSubject, fields: ProjectField[]) {
  const id = subjectField(subject);
  return id ? fields.find((field) => field.id === id) : undefined;
}

function nameOf(subject: FilterSubject, fields: ProjectField[]) {
  return subjectField(subject) ? (fieldOf(subject, fields)?.name ?? "Field") : subjectNames[subject as BaseSubject];
}

function iconOf(subject: FilterSubject) {
  if (subjectField(subject)) return undefined;
  const Icon = subjectIcons[subject as BaseSubject];
  return <Icon />;
}

function isDateSubject(subject: FilterSubject, fields: ProjectField[]) {
  return subject === "start" || subject === "due" || fieldOf(subject, fields)?.kind === "date";
}

function fieldOptions(field: ProjectField): Option[] {
  switch (field.kind) {
    case "select":
    case "multiselect":
      return [
        ...field.options.map((option) => ({ value: option, label: option })),
        { value: "none", label: "Not set" },
      ];
    case "checkbox":
      return [
        { value: "true", label: "Checked" },
        { value: "false", label: "Not checked" },
      ];
    default:
      return [
        { value: "set", label: "Set" },
        { value: "none", label: "Not set" },
      ];
  }
}

function options(
  subject: FilterSubject,
  people: TaskPeople,
  labels: TaskLabel[],
  me: string,
  fields: ProjectField[] = [],
): Option[] {
  const field = fieldOf(subject, fields);
  if (subjectField(subject)) return field ? fieldOptions(field) : [];
  switch (subject as BaseSubject) {
    case "status":
      return taskStatuses.map((status) => ({
        value: status,
        label: taskStatusName(status),
        icon: <TaskStatusMark status={status} bare />,
      }));
    case "priority":
      return taskPriorities.map((priority) => ({
        value: priority,
        label: taskPriorityName(priority),
        icon: <PriorityMark priority={priority} bare />,
      }));
    case "assignee":
      return [
        { value: "none", label: "No one", icon: <PersonOrAgentFace people={people} size="glyph" /> },
        ...people.members
          .slice()
          .sort((a, b) => (a.user_id === me ? -1 : b.user_id === me ? 1 : 0))
          .map((member) => ({
            value: `user:${member.user_id}`,
            label: member.user_id === me ? `${member.name} (you)` : member.name,
            icon: <PersonOrAgentFace userId={member.user_id} people={people} size="glyph" />,
          })),
        ...people.agents.map((agent) => ({
          value: `agent:${agent.id}`,
          label: agent.name,
          icon: <PersonOrAgentFace agentId={agent.id} people={people} size="glyph" />,
        })),
      ];
    case "labels":
      return labels.map((label) => ({
        value: label.id,
        label: label.name,
        icon: <TagDot color={label.tone} label={label.name} />,
      }));
    case "start":
      return [{ value: "none", label: "No start date" }];
    case "due":
      return [
        { value: "this_week", label: "Due this week" },
        { value: "next_week", label: "Due next week" },
        { value: "none", label: "No due date" },
      ];
  }
}

function countFor(subject: FilterSubject, value: string, tasks: SpaceTask[]) {
  const fieldId = subjectField(subject);
  if (fieldId) {
    if (value === "none" || value === "set" || value === "false" || value === "true") return undefined;
    return tasks.filter((task) => picks(task.fields?.[fieldId] ?? "").concat(task.fields?.[fieldId] ?? "").includes(value)).length;
  }
  switch (subject) {
    case "status":
      return tasks.filter((task) => task.status === value).length;
    case "priority":
      return tasks.filter((task) => task.priority === value).length;
    case "assignee":
      return tasks.filter((task) => assigneeKey(task) === value).length;
    case "labels":
      return tasks.filter((task) => task.label_ids.includes(value)).length;
    default:
      return undefined;
  }
}

function conditionWords(condition: DateCondition) {
  switch (condition.kind) {
    case "on":
      return `On ${dayLabel(condition.day)}`;
    case "before":
      return `Before ${dayLabel(condition.day)}`;
    case "after":
      return `After ${dayLabel(condition.day)}`;
    case "between":
      return `${dayLabel(condition.from)} – ${dayLabel(condition.to)}`;
  }
}

function DateConditionDialog({
  title,
  start,
  onApply,
  onClose,
}: {
  title: string;
  start?: DateCondition;
  onApply(condition: DateCondition): void;
  onClose(): void;
}) {
  const today = dayString(new Date());
  const [kind, setKind] = useState<DateCondition["kind"]>(start?.kind ?? "on");
  const [first, setFirst] = useState(start ? (start.kind === "between" ? start.from : start.day) : today);
  const [second, setSecond] = useState(start?.kind === "between" ? start.to : today);
  const [month, setMonth] = useState(first);
  const [month2, setMonth2] = useState(second);
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : onClose())}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3">
          <ChoiceGroup
            label="How"
            fill
            value={kind}
            onChange={setKind}
            options={[
              { value: "on", label: "On" },
              { value: "before", label: "Before" },
              { value: "after", label: "After" },
              { value: "between", label: "Between" },
            ]}
          />
          <div className="grid grid-cols-2 gap-3">
            <MonthGrid
              label={kind === "between" ? "From" : "Day"}
              month={month}
              onMonthChange={setMonth}
              value={first}
              onPick={setFirst}
            />
            {kind === "between" ? (
              <MonthGrid
                label="To"
                month={month2}
                onMonthChange={setMonth2}
                value={second}
                min={first}
                onPick={setSecond}
              />
            ) : null}
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            onClick={() => {
              onApply(
                kind === "between"
                  ? { kind, from: first, to: second < first ? first : second }
                  : { kind, day: first },
              );
              onClose();
            }}
          >
            Apply
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

const subjects: BaseSubject[] = ["status", "assignee", "priority", "labels", "start", "due"];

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
  const current = filter.subjects.find((item) => item.subject === subject) ?? {
    subject,
    values: [],
    negated: false,
  };
  return (
    <>
      {options(subject, people, labels, me, fields).map((option) => {
        const count = countFor(subject, option.value, tasks);
        return (
          <MenuCheckItem
            key={option.value}
            icon={option.icon}
            label={count === undefined ? option.label : `${option.label} ${count}`}
            checked={current.values.includes(option.value)}
            closeOnSelect={false}
            onCheckedChange={(on) =>
              onFilter(setSubject(filter, { ...current, values: toggleValue(current.values, option.value, on) }))
            }
          />
        );
      })}
      {isDateSubject(subject, fields) ? (
        <>
          <MenuSeparator />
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
          {subjects
            .filter((subject) => !(hideStatus && subject === "status"))
            .filter((subject) => subject !== "labels" || labels.length)
            .map((subject) => {
              const Icon = subjectIcons[subject];
              return (
                <MenuSubmenu key={subject} icon={<Icon />} label={subjectNames[subject]}>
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
        </DropdownMenuContent>
      </DropdownMenu>
      {dates ? (
        <DateConditionDialog
          title={nameOf(dates, fields)}
          start={filter.subjects.find((item) => item.subject === dates)?.condition}
          onApply={(condition) => {
            const current = filter.subjects.find((item) => item.subject === dates) ?? {
              subject: dates,
              values: [],
              negated: false,
            };
            onFilter(setSubject(filter, { ...current, condition }));
          }}
          onClose={() => setDates(null)}
        />
      ) : null}
    </>
  );
}

function operatorsFor(item: SubjectFilter, fields: ProjectField[]) {
  const many = item.values.length + (item.condition ? 1 : 0) > 1;
  if (item.subject === "labels" || fieldOf(item.subject, fields)?.kind === "multiselect")
    return [
      { value: "any", label: many ? "include any of" : "include" },
      { value: "all", label: "include all of" },
      { value: "not", label: "exclude" },
    ];
  return [
    { value: "is", label: many ? "is any of" : "is" },
    { value: "not", label: many ? "is none of" : "is not" },
  ];
}

function operatorOf(item: SubjectFilter, fields: ProjectField[]) {
  if (item.negated) return "not";
  if (item.subject === "labels" || fieldOf(item.subject, fields)?.kind === "multiselect")
    return item.all ? "all" : "any";
  return "is";
}

export function TaskFilterBar({
  filter,
  tasks,
  people,
  labels,
  me,
  fields = [],
  onFilter,
}: {
  filter: TaskFilter;
  tasks: SpaceTask[];
  people: TaskPeople;
  labels: TaskLabel[];
  me: string;
  fields?: ProjectField[];
  onFilter(next: TaskFilter): void;
}) {
  const [dates, setDates] = useState<FilterSubject | null>(null);
  const active = filter.subjects.filter((item) => item.values.length || item.condition);
  if (!active.length) return null;
  return (
    <>
      <FilterBar onClear={() => onFilter({ ...filter, subjects: [] })}>
        {active.map((item) => {
          const all = options(item.subject, people, labels, me, fields);
          const names = [
            ...item.values.map((value) => all.find((option) => option.value === value)?.label ?? value),
            ...(item.condition ? [conditionWords(item.condition)] : []),
          ];
          return (
            <FilterChip
              key={item.subject}
              icon={iconOf(item.subject)}
              subject={nameOf(item.subject, fields)}
              operator={operatorOf(item, fields)}
              operators={operatorsFor(item, fields)}
              onOperator={(operator) =>
                onFilter(
                  setSubject(filter, {
                    ...item,
                    negated: operator === "not",
                    all: operator === "all",
                  }),
                )
              }
              value={names.length > 2 ? `${names.length} picked` : names.join(", ")}
              picker={(trigger) => (
                <DropdownMenu>
                  <DropdownMenuTrigger asChild>{trigger}</DropdownMenuTrigger>
                  <DropdownMenuContent align="start">
                    <SubjectItems
                      subject={item.subject}
                      filter={filter}
                      tasks={tasks}
                      people={people}
                      labels={labels}
                      me={me}
                      fields={fields}
                      onFilter={onFilter}
                      onDates={setDates}
                    />
                  </DropdownMenuContent>
                </DropdownMenu>
              )}
              onRemove={() => onFilter({ ...filter, subjects: filter.subjects.filter((other) => other.subject !== item.subject) })}
            />
          );
        })}
      </FilterBar>
      {dates ? (
        <DateConditionDialog
          title={nameOf(dates, fields)}
          start={filter.subjects.find((item) => item.subject === dates)?.condition}
          onApply={(condition) => {
            const current = filter.subjects.find((item) => item.subject === dates);
            if (current) onFilter(setSubject(filter, { ...current, condition }));
          }}
          onClose={() => setDates(null)}
        />
      ) : null}
    </>
  );
}

