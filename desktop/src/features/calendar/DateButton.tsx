import { useState } from "react";
import {
  DatePickerMenu,
  MenuTrigger,
  Popover,
  PopoverContent,
  dayLabel,
  type DayString,
} from "@misty-ui/desktop";
import { useCalendarWeekStart } from "./calendarView";

/** A day that is changed where it stands. */
export function DateButton(props: {
  label: string;
  value: DayString | null;
  /** What it says without a day. */
  empty?: string;
  min?: DayString;
  onChange: (day: DayString) => void;
}) {
  const [open, setOpen] = useState(false);
  const weekStart = useCalendarWeekStart();
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <MenuTrigger
        kind="popover"
        size="sm"
        chevron={false}
        label={props.label}
        value={props.value ? dayLabel(props.value) : props.empty}
      />
      <PopoverContent kind="flush" align="start" aria-label={props.label}>
        <DatePickerMenu
          required
          label={props.label}
          placeholder="Go to a date…"
          value={props.value ?? ""}
          min={props.min}
          weekStart={weekStart}
          onChange={(day) => {
            setOpen(false);
            if (day) props.onChange(day);
          }}
        />
      </PopoverContent>
    </Popover>
  );
}
