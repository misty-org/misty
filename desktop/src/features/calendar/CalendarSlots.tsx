import { useMemo } from "react";
import { Portal, type DayString } from "@misty-ui/desktop";
import type { CalendarTask } from "./calendarTasks";
import { useCalendarStore } from "./calendarStore";
import type { CalendarLook } from "./calendarView";
import { CalendarSearch } from "./CalendarSearch";
import { CalendarSearchBox } from "./CalendarSearchBox";
import { CalendarSidebar } from "./CalendarSidebar";

const noTasks: readonly CalendarTask[] = [];

/** What the calendar puts in the window's sidebar: its search, and its months, layers and tasks to plan. */
export function CalendarSlots({
  header,
  body,
  searchBox,
  query,
  onQuery,
  timezone,
  tasks,
  onLook,
  go,
  onOpenFound,
  ...sidebar
}: Omit<
  React.ComponentProps<typeof CalendarSidebar>,
  "onPick" | "onToggle" | "onColor" | "toPlan" | "search"
> & {
  header?: HTMLElement | null;
  body?: HTMLElement | null;
  searchBox: React.RefObject<HTMLInputElement | null>;
  query: string;
  onQuery(query: string): void;
  timezone: string;
  tasks: readonly CalendarTask[];
  onLook(change: Partial<CalendarLook>): void;
  go(day: DayString): void;
  /** Opens an item that was searched for. */
  onOpenFound(eventId: string): void;
}) {
  const { look, onOpenTask } = sidebar;
  const events = useCalendarStore((state) => state.events);
  const tasksHidden = look.hidden.includes("tasks");
  const toPlan = useMemo(() => {
    if (tasksHidden) return noTasks;
    const planned = new Set(events.map((item) => item.linked_task_id));
    return tasks.filter((task) => task.mine && !task.due && !planned.has(task.id));
  }, [events, tasks, tasksHidden]);
  const found = (day: DayString | "") => {
    if (day) go(day);
    onQuery("");
  };
  return (
    <>
      {header ? (
        <Portal container={header}>
          <CalendarSearchBox searchBox={searchBox} query={query} onQuery={onQuery} onJump={go} />
        </Portal>
      ) : null}
      {body ? (
        <Portal container={body}>
          <CalendarSidebar
            {...sidebar}
            onPick={go}
            onToggle={(id) =>
              onLook({
                hidden: look.hidden.includes(id)
                  ? look.hidden.filter((other) => other !== id)
                  : [...look.hidden, id],
              })
            }
            onColor={(id, color) => onLook({ colors: { ...look.colors, [id]: color } })}
            toPlan={toPlan}
            search={
              query.trim() ? (
                <CalendarSearch
                  query={query}
                  timezone={timezone}
                  tasks={tasks}
                  onJump={found}
                  onOpenTask={(task) => {
                    found(task.due ?? "");
                    onOpenTask(task.id);
                  }}
                  onOpen={({ record, day }) => {
                    found(day);
                    onOpenFound(record.id);
                  }}
                />
              ) : undefined
            }
          />
        </Portal>
      ) : null}
    </>
  );
}
