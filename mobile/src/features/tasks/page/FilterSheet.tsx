import {
  choicePicked,
  conditionFrom,
  conditionKinds,
  conditionWords,
  filterOptionCount,
  filterOptions,
  filterSubjects,
  isDateSubject,
  operatorOf,
  operatorsFor,
  resetFilters,
  setChoice,
  setOperator,
  subjectFilter,
  subjectName,
  type FilterOption,
} from "@misty/core/tasks/taskFilters";
import type { TeamField, SpaceTask } from "@misty/core/tasks/taskTypes";
import { fieldSubject, filterCount, setSubject, type DateCondition, type FilterSubject, type SubjectFilter } from "@misty/core/tasks/taskView";
import { BottomSheet, Button, ButtonPair, ChoiceGroup, dayLabel, dayString, GroupRow, Icon, MonthGrid, OptionRow, PriorityMark, RowGroup, TaskStatusMark, type DayString } from "@misty-ui/mobile";
import { CalendarClock, CalendarDays, CalendarPlus, Flag, GitCompareArrows, SlidersHorizontal, UserRoundPen, type LucideIcon } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { me, useChats } from "@/state/chatStore";
import { isWholeSpace, teamsOf, useTasks, useTaskView } from "@/state/taskStore";
import { ProjectMark } from "../ProjectMark";
import { TaskFace } from "../TaskFace";
import { fieldIcons } from "../TaskFieldSheet";
import { TeamMark } from "../TeamMark";
import { ToneMark } from "../ToneMark";
import { usePlanning } from "./usePlanning";

const icons: Record<string, LucideIcon> = { ...fieldIcons, milestone: Flag, relation: GitCompareArrows, creator: UserRoundPen, created: CalendarPlus, updated: CalendarClock };

function markOf({ status, priority, labelTone, userId, teamId, projectId }: FilterOption) {
  if (status) return <TaskStatusMark status={status} bare />;
  if (priority) return <PriorityMark priority={priority} bare />;
  if (labelTone !== undefined) return <ToneMark tone={labelTone} />;
  if (userId !== undefined) return <TaskFace personId={userId || undefined} size="sm" />;
  if (teamId) return <TeamMark id={teamId} />;
  if (projectId) return <ProjectMark id={projectId} />;
  return undefined;
}

/** What the open view leaves out: every fact of a task, then the choices of one, then the days for a date. */
export function FilterSheet(props: { open: boolean; /** What the choices are counted among. */ tasks: readonly SpaceTask[]; fields: readonly TeamField[]; onClose: () => void }) {
  if (!props.open) return null;
  return <OpenFilterSheet {...props} />;
}

function OpenFilterSheet({ open, tasks, fields, onClose }: { open: boolean; tasks: readonly SpaceTask[]; fields: readonly TeamField[]; onClose: () => void }) {
  const { filter, scope } = useTaskView();
  const teams = useTasks((state) => state.teams);
  const every = useTasks((state) => state.labels);
  const setFilter = useTasks((state) => state.setFilter);
  const people = useChats((state) => state.people);
  const spaces = useChats((state) => state.spaces);
  const spaceId = useChats((state) => state.spaceId);
  const { projects, cycles, estimates, uses } = usePlanning();
  const [subject, setSubjectShown] = useState<FilterSubject>();
  /** The days being picked, in place of the choices. */
  const [days, setDays] = useState<Days>();
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setSubjectShown(undefined);
      setDays(undefined);
    }
  }
  const inside = spaces.find((space) => space.id === spaceId)?.memberIds ?? [];
  const members = people.filter((person) => inside.includes(person.id) && !person.ownerId).map(({ id, name }) => ({ user_id: id, name }));
  const labels = every.filter((label) => label.space_id === spaceId);
  const from = { members, labels, me, fields, projects, cycles, estimates, teams: teamsOf(scope, teams) };
  const current = subject && subjectFilter(filter, subject);
  const words = (item: SubjectFilter) => {
    if (!item.values.length && !item.condition) return undefined;
    const picked = [...filterOptions(item.subject, from).filter((option) => choicePicked(item, option.value)).map((option) => option.label), ...(item.condition ? [conditionWords(item.condition)] : [])];
    const operator = operatorsFor(item, fields).find((option) => option.value === operatorOf(item, fields))?.label ?? "is";
    return picked.length === 1 ? `${operator} ${picked[0]}` : `${operator} ${picked.length}`;
  };
  const subjects = [...filterSubjects.filter((item) => (item === "labels" ? labels.length : item === "team" ? isWholeSpace(scope) : uses(item))), ...fields.map((field) => fieldSubject(field.id))];

  return (
    <BottomSheet
      open={open}
      onClose={onClose}
      label="Filter"
      title={current ? subjectName(current.subject, fields) : "Filter"}
      footer={
        <ButtonPair className="px-3 pt-3">
          {current ? (
            <Button size="lg" variant="quiet" label="Back" onPress={() => (days ? setDays(undefined) : setSubjectShown(undefined))} />
          ) : (
            <Button size="lg" variant="quiet" label="Reset filters" disabled={!filterCount(filter)} onPress={() => setFilter(resetFilters(filter))} />
          )}
          {current && days ? (
            <Button
              size="lg"
              variant="primary"
              label="Apply"
              onPress={() => {
                setFilter(setSubject(filter, { ...current, condition: conditionFrom(days.kind, days.first, days.second) }));
                setDays(undefined);
              }}
            />
          ) : (
            <Button size="lg" variant="primary" label="Done" onPress={onClose} />
          )}
        </ButtonPair>
      }
    >
      {current && days ? (
        <DaysPicker days={days} onChange={setDays} />
      ) : current ? (
        <>
          {current.values.length || current.condition ? (
            <View className="px-3 pb-2">
              <ChoiceGroup label="How" value={operatorOf(current, fields)} options={operatorsFor(current, fields)} onChange={(operator) => setFilter(setOperator(filter, current, operator))} />
            </View>
          ) : null}
          {filterOptions(current.subject, from).map((option) => {
            const on = choicePicked(current, option.value);
            const count = filterOptionCount(current.subject, option.value, tasks);
            return (
              <OptionRow
                key={option.value}
                many
                label={option.label}
                detail={count === undefined ? undefined : String(count)}
                mark={markOf(option)}
                selected={on}
                onPress={() => setFilter(setChoice(filter, current.subject, option.value, !on))}
              />
            );
          })}
          {isDateSubject(current.subject, fields) ? (
            <>
              {current.condition ? <OptionRow many label={conditionWords(current.condition)} selected onPress={() => setFilter(setSubject(filter, { ...current, condition: undefined }))} /> : null}
              <OptionRow label="Pick days…" mark={<Icon icon={CalendarDays} color="cream-muted" />} onPress={() => setDays(daysOf(current.condition))} />
            </>
          ) : null}
        </>
      ) : (
        <RowGroup>
          {subjects.map((item) => <GroupRow key={item} icon={icons[item] ?? SlidersHorizontal} label={subjectName(item, fields)} value={words(subjectFilter(filter, item))} onPress={() => setSubjectShown(item)} />)}
        </RowGroup>
      )}
    </BottomSheet>
  );
}

type Days = { kind: DateCondition["kind"]; first: DayString; second: DayString; /** Which end of a span the month sets. */ end: "from" | "to"; month: DayString };

function daysOf(condition?: DateCondition): Days {
  const today = dayString(new Date());
  const first = condition ? (condition.kind === "between" ? condition.from : condition.day) : today;
  return { kind: condition?.kind ?? "on", first, second: condition?.kind === "between" ? condition.to : today, end: "from", month: first };
}

/** The days a date has to be on, before, after or between. */
function DaysPicker({ days, onChange }: { days: Days; onChange: (days: Days) => void }) {
  const { kind, first, end, month } = days;
  const second = days.second < first ? first : days.second;
  const last = kind === "between" && end === "to";
  return (
    <>
      <View className="gap-2 px-3 pb-2">
        <ChoiceGroup label="How" value={kind} options={conditionKinds} onChange={(kind) => onChange({ ...days, kind, end: "from", month: first })} />
        {kind === "between" ? (
          <ChoiceGroup
            label="Which day"
            value={end}
            options={[{ value: "from", label: `From ${dayLabel(first)}` }, { value: "to", label: `To ${dayLabel(second)}` }]}
            onChange={(end) => onChange({ ...days, end, month: end === "from" ? first : second })}
          />
        ) : null}
      </View>
      <MonthGrid
        month={month}
        onMonthChange={(month) => onChange({ ...days, month })}
        value={last ? second : first}
        min={last ? first : undefined}
        onPick={(day) => onChange(last ? { ...days, second: day } : { ...days, first: day, end: kind === "between" ? "to" : end })}
      />
    </>
  );
}
