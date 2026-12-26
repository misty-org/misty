import { useEffect, useRef, type ReactNode } from "react";
import {
  FramedPage,
  ToolSuspense,
  lazyTool,
  type DayString,
  type FramedPageColumn,
} from "@misty/ui";
import type { CalendarTask } from "@/features/calendar";
import type { TaskPageActions } from "./use_task_page_actions";
import type { TasksPageState } from "./use_tasks_page_state";

const Calendar = lazyTool(async () => ({
  default: (await import("@/features/calendar")).CalendarPage,
}));

const dayOf = (date: string | undefined) => date?.slice(0, 10) as DayString | undefined;

/** The open view as a calendar: its tasks on the owner's own days. */
export function TasksCalendar({
  s,
  a,
  toolbar,
  toolbarLine,
  sidebarSlot,
  end,
}: {
  s: TasksPageState;
  a: TaskPageActions;
  toolbar: ReactNode[];
  toolbarLine: boolean;
  /** The place in the page's sidebar for the month and the calendars. */
  sidebarSlot: HTMLElement | null;
  end: FramedPageColumn | null;
}) {
  // Tasks asked for by who has them are shown, whoever that is.
  const anyones = s.filter.subjects.some(({ subject }) => subject === "assignee");
  const tasks: CalendarTask[] = s.openTasks.map((task) => ({
    id: task.id,
    key: task.key,
    title: task.title,
    place: s.teams.find((team) => team.id === task.team_id)?.name ?? "",
    due: dayOf(task.due_on),
    start: dayOf(task.start_on),
    mine: anyones || task.assignee_user_id === s.me,
  }));
  const latest = useRef(s);
  useEffect(() => {
    latest.current = s;
  });
  return (
    <ToolSuspense
      label="Loading the calendar"
      what="the calendar"
      frame={(state) => (
        <FramedPage toolbar={toolbar} toolbarLine={toolbarLine} end={end}>
          {state}
        </FramedPage>
      )}
    >
      <Calendar
        toolbar={toolbar}
        toolbarLine={toolbarLine}
        sidebarSlot={sidebarSlot}
        end={end}
        tasks={tasks}
        spaces={s.spaces}
        openTaskId={s.openTask?.id ?? null}
        onOpenTask={(id) => {
          const task = s.findTask(id);
          if (task) a.open(task);
          else s.setOpenId(null);
        }}
        onPlaceTask={async (id, { due, start }) => {
          const { findTask, data } = latest.current;
          const task = findTask(id);
          if (task) await data.update(task, { due_on: due, ...(start ? { start_on: start } : {}) });
        }}
        onPlanTask={(id) => {
          const task = s.findTask(id);
          if (task) a.plan(task);
        }}
        onDone={a.did}
      />
    </ToolSuspense>
  );
}
