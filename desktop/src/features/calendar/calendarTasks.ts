import type { ReactNode } from "react";
import type { DayString, FramedPageColumn } from "@misty-ui/desktop";

/** A Space's task as the calendar shows it. */
export interface CalendarTask {
  id: string;
  key: string;
  title: string;
  /** The project it is in. */
  place: string;
  /** The day it is due. One without a day waits in the list beside the calendar. */
  due?: DayString;
  start?: DayString;
  /** The owner's own. The others are shown only when asked for. */
  mine: boolean;
}

export type CalendarTaskDates = Required<Pick<CalendarTask, "due">> & Pick<CalendarTask, "start">;

/** What the calendar gets from the Tasks page it is part of. */
export interface CalendarPageProps {
  /** The page's own rows, over the calendar. */
  toolbar?: ReactNode[];
  toolbarLine?: boolean;
  /** The place in the page's sidebar header for the search box. */
  sidebarHeaderSlot?: HTMLElement | null;
  /** The place in the page's sidebar for the month, the calendars and what is still to plan. */
  sidebarSlot?: HTMLElement | null;
  /** Opens the page's sidebar when it is hidden (for example when pressing `/` to search). */
  onShowSidebar?: () => void;
  onToggleSidebar?: () => void;
  /** What the page shows at the end, such as the open task, in place of the calendar's details. */
  end?: FramedPageColumn | null;
  tasks: readonly CalendarTask[];
  spaces: readonly { id: string; name: string }[];
  openTaskId: string | null;
  onOpenTask(taskId: string | null): void;
  onPlaceTask(taskId: string, dates: CalendarTaskDates): Promise<unknown>;
  onPlanTask(taskId: string): void;
  /** Says what was done, with `undo` on offer there and on ⌘Z. */
  onDone(message: string, undo: () => Promise<unknown>): void;
}
