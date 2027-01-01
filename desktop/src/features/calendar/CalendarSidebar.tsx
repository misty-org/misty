import { useState, type PointerEvent, type ReactNode } from "react";
import { CalendarPlus, SlidersHorizontal } from "lucide-react";
import {
  IconButton,
  ListRow,
  MenuSubmenu,
  MonthGrid,
  SectionHeading,
  TagDot,
  type DayString,
} from "@misty-ui/desktop";
import { SidebarMigrationCard } from "@features/account/migrations";
import { calendarKindIds, calendarKinds, colorOfKind, type CalendarKindId } from "./calendarKinds";
import type { CalendarTask } from "./calendarTasks";
import type { CalendarLook } from "./calendarView";
import { ColorChoices } from "./ColorChoices";

/** How many tasks to plan are listed until the rest are asked for. */
const fewTasks = 12;

/** The owner's tasks without a day, each to open or to give its time in the calendar. */
function TasksToPlan(props: {
  tasks: readonly CalendarTask[];
  openTaskId: string | null;
  onOpenTask: (taskId: string) => void;
  onPlanTask: (taskId: string) => void;
  onDragTask: (press: PointerEvent<HTMLElement>, task: CalendarTask) => void;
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
          onPointerDown={(press) => props.onDragTask(press, task)}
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
  look: CalendarLook;
  onToggle: (kind: CalendarKindId) => void;
  onColor: (kind: CalendarKindId, color: number) => void;
  onUsableHours: () => void;
  toPlan: readonly CalendarTask[];
  openTaskId: string | null;
  onOpenTask: (taskId: string) => void;
  onPlanTask: (taskId: string) => void;
  /** Takes hold of a task, to put it on a day or at an hour. */
  onDragTask: (press: PointerEvent<HTMLElement>, task: CalendarTask) => void;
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
          weekStart={props.look.weekStart}
          weekNumbers={props.look.weekNumbers}
          onPick={props.onPick}
        />
      </div>
      <div className="flex flex-col">
        <SectionHeading title="Calendars" />
        {calendarKindIds.map((id) => {
          const shown = !props.look.hidden.includes(id);
          const { label } = calendarKinds[id];
          const color = colorOfKind(id, props.look.colors);
          return (
            <ListRow
              key={id}
              label={label}
              leading={<TagDot shape="square" hollow={!shown} color={color} label={label} />}
              aria-pressed={shown}
              onOpen={() => props.onToggle(id)}
              menu={
                <MenuSubmenu label="Color" width="sm">
                  <ColorChoices color={color} onPick={(tone) => props.onColor(id, tone)} />
                </MenuSubmenu>
              }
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
          onDragTask={props.onDragTask}
        />
      ) : null}
      <ListRow label="Usable hours" leading={SlidersHorizontal} onOpen={props.onUsableHours} />
      <SidebarMigrationCard surface="calendar" />
    </div>
  );
}
