import { useState, type ReactNode } from "react";
import { CalendarPlus, SlidersHorizontal } from "lucide-react";
import { IconButton, ListRow, MonthGrid, SectionHeading, TagDot, type DayString } from "@misty/ui";
import { calendarKindIds, calendarKinds, type CalendarKindId } from "./calendar_kinds";
import type { CalendarTask } from "./calendar_tasks";

/** How many tasks to plan are listed until the rest are asked for. */
const fewTasks = 12;

/** The owner's tasks without a day, each to open or to give its time in the calendar. */
function TasksToPlan(props: {
  tasks: readonly CalendarTask[];
  openTaskId: string | null;
  onOpenTask: (taskId: string) => void;
  onPlanTask: (taskId: string) => void;
}) {
  const [all, setAll] = useState(false);
  const shown = all ? props.tasks : props.tasks.slice(0, fewTasks);
  const more = props.tasks.length - shown.length;
  return (
    <div className="flex flex-col">
      <SectionHeading title="To plan" />
      {shown.map((task) => (
        <ListRow
          key={task.id}
          label={task.title}
          description={`${task.key} in ${task.place}`}
          selected={task.id === props.openTaskId}
          onOpen={() => props.onOpenTask(task.id)}
          trailing={
            <IconButton
              label={`Plan time for ${task.key}`}
              onClick={() => props.onPlanTask(task.id)}
            >
              <CalendarPlus />
            </IconButton>
          }
        />
      ))}
      {more ? <ListRow label={`Show ${more} more`} onOpen={() => setAll(true)} /> : null}
    </div>
  );
}

/** The calendar's part of the page's sidebar: a month to jump from, then what is drawn on it. */
export function CalendarSidebar(props: {
  day: DayString;
  today: DayString;
  /** The days the calendar draws, or none for a whole month. */
  band?: { from: DayString; to: DayString };
  onPick: (day: DayString) => void;
  hidden: ReadonlyArray<CalendarKindId>;
  onToggle: (kind: CalendarKindId) => void;
  onUsableHours: () => void;
  toPlan: readonly CalendarTask[];
  openTaskId: string | null;
  onOpenTask: (taskId: string) => void;
  onPlanTask: (taskId: string) => void;
  /** Live search results shown in place of the sidebar body while typing. */
  search?: ReactNode;
}) {
  // The month follows the day shown, until its arrows browse away from it.
  const [browsed, setBrowsed] = useState({ from: props.day, month: props.day });
  const month = browsed.from === props.day ? browsed.month : props.day;
  if (props.search) return <div className="flex min-h-0 flex-1 flex-col">{props.search}</div>;
  return (
    <div className="flex flex-col gap-2">
      <div>
        <MonthGrid
          look="sidebar"
          label="Go to day"
          month={month}
          onMonthChange={(next) => setBrowsed({ from: props.day, month: next })}
          value={props.day}
          band={props.band}
          today={props.today}
          onPick={props.onPick}
        />
      </div>
      <div className="flex flex-col">
        <SectionHeading title="Calendars" />
        {calendarKindIds.map((id) => {
          const shown = !props.hidden.includes(id);
          const { label, color } = calendarKinds[id];
          return (
            <ListRow
              key={id}
              label={label}
              leading={<TagDot shape="square" hollow={!shown} color={color} label={label} />}
              aria-pressed={shown}
              onOpen={() => props.onToggle(id)}
            />
          );
        })}
      </div>
      {props.toPlan.length ? (
        <TasksToPlan
          tasks={props.toPlan}
          openTaskId={props.openTaskId}
          onOpenTask={props.onOpenTask}
          onPlanTask={props.onPlanTask}
        />
      ) : null}
      <ListRow label="Usable hours" leading={SlidersHorizontal} onOpen={props.onUsableHours} />
    </div>
  );
}
