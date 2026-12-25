import { useState } from "react";
import { SlidersHorizontal } from "lucide-react";
import { ListRow, MonthGrid, SectionHeading, Separator, TagDot, type DayString } from "@misty/ui";
import { calendarKindIds, calendarKinds, type CalendarKindId } from "./calendar_kinds";

/** The calendar's own column: a month to jump from, then what is drawn and the hours it plans in. */
export function CalendarSidebar(props: {
  day: DayString;
  today: DayString;
  /** The days the calendar draws, or none for a whole month. */
  band?: { from: DayString; to: DayString };
  onPick: (day: DayString) => void;
  hidden: ReadonlyArray<CalendarKindId>;
  onToggle: (kind: CalendarKindId) => void;
  onUsableHours: () => void;
}) {
  // The month follows the day shown, until its arrows browse away from it.
  const [browsed, setBrowsed] = useState({ from: props.day, month: props.day });
  const month = browsed.from === props.day ? browsed.month : props.day;
  return (
    <div className="misty-scrollbar-stable flex h-full min-h-0 flex-col overflow-y-auto pb-2">
      <div className="px-1.5">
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
      <div className="flex flex-col px-2 pt-2">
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
      <Separator className="my-2" />
      <div className="flex flex-col px-2">
        <ListRow label="Usable hours" leading={SlidersHorizontal} onOpen={props.onUsableHours} />
      </div>
    </div>
  );
}
