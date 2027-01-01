import { useState } from "react";
import { ContextMenu, ContextMenuTrigger } from "@misty-ui/desktop";
import type { CalendarEventRecord } from "@misty/core/calendar/calendarTypes";
import { CalendarGrid } from "./CalendarGrid";
import { CalendarMenu, type CalendarTarget } from "./CalendarMenu";
import { placeUnder, type CalendarPlace } from "./calendarPoint";
import { repeatDayOf } from "./calendarRepeats";
import { draftId } from "./calendarShownItems";
import type { CalendarPicked } from "./useCalendarPicked";

/** The item on the calendar that was pressed, as its block's id, or "". */
const blockOf = (pressed: EventTarget) =>
  (pressed instanceof Element &&
    pressed.closest<HTMLElement>("[data-calendar-item]")?.dataset.calendarItem) ||
  "";

/** The days themselves. Shift picks several items, and a right click opens their menu. */
export function CalendarDays({
  area,
  picked,
  timezone,
  onLetGo,
  onOpenTask,
  onNew,
  onShortcuts,
  ...days
}: React.ComponentProps<typeof CalendarGrid> & {
  area: React.RefObject<HTMLDivElement | null>;
  picked: CalendarPicked;
  timezone: string;
  /** Lets go of what is picked, where something is. */
  onLetGo?(): void;
  onOpenTask(taskId: string): void;
  onNew(place: CalendarPlace): void;
  onShortcuts(): void;
}) {
  const { grid, look, onOpen, onComplete } = days;
  const [target, setTarget] = useState<CalendarTarget>({ gridId: "", place: null });
  return (
    <ContextMenu>
      <ContextMenuTrigger asChild>
        <div
          ref={area}
          className="flex min-h-0 flex-1 flex-col overflow-hidden"
          onClickCapture={(event) => {
            const gridId = blockOf(event.target);
            if (!event.shiftKey) {
              if (gridId) onLetGo?.();
              return;
            }
            if (!gridId || !grid.eventIdByGridId[gridId]) return;
            event.preventDefault();
            event.stopPropagation();
            picked.toggle(gridId);
          }}
          onContextMenuCapture={(event) => {
            const gridId = blockOf(event.target);
            const at = placeUnder(area.current, event.clientX, event.clientY);
            setTarget({ gridId: gridId === draftId ? "" : gridId, place: at });
            if (!picked.ids.includes(gridId))
              picked.setChosen(grid.eventIdByGridId[gridId] ? [gridId] : []);
          }}
        >
          <CalendarGrid {...days} />
        </div>
      </ContextMenuTrigger>
      <CalendarMenu
        target={target}
        task={grid.taskByDueId[target.gridId]}
        picked={picked}
        colors={look.colors}
        onOpen={(gridId) => {
          picked.setChosen([]);
          onOpen(gridId);
        }}
        onOpenTask={onOpenTask}
        onComplete={(item: CalendarEventRecord, completed, gridId) =>
          onComplete(item, completed, repeatDayOf(item, gridId, timezone))
        }
        onNew={onNew}
        onShortcuts={onShortcuts}
      />
    </ContextMenu>
  );
}
