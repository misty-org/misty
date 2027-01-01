import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  IconButton,
  InspectorRow,
  MenuRadioGroup,
  MenuRadioItem,
  MenuTrigger,
  Stepper,
  Text,
  type DayString,
} from "@misty-ui/desktop";
import { X } from "lucide-react";
import type { CalendarRecurrence } from "@misty/core/calendar/calendarTypes";
import { wallTimeOf, wallTimeToIso } from "@misty/core/calendar/weekLayout";
import { repeatWeekdays } from "./calendarItemFields";
import { useCalendarWeekStart } from "./calendarView";
import { DateButton } from "./DateButton";

const units = { daily: "day", weekly: "week", monthly: "month", yearly: "year" } as const;
type Freq = keyof typeof units;

const shortDay = new Intl.DateTimeFormat(undefined, { weekday: "narrow" });
const longDay = new Intl.DateTimeFormat(undefined, { weekday: "long" });
// February 1, 2026 was a Sunday, day 0.
const dayOfWeek = (day: number) => new Date(2026, 1, 1 + day);

/** A repeat of someone's own: every so many weeks, on these days, until then. */
export function CalendarRepeatRule({
  rule,
  first,
  timezone,
  onChange,
}: {
  rule: CalendarRecurrence;
  /** The first day of the item. */
  first: DayString;
  timezone: string;
  onChange(rule: CalendarRecurrence): void;
}) {
  const weekStart = useCalendarWeekStart();
  const freq: Freq = rule.freq ?? "weekly";
  const interval = rule.interval ?? 1;
  const days = repeatWeekdays(rule, first);
  const until = rule.until ? (wallTimeOf(rule.until, timezone).day as DayString) : null;
  const change = (patch: CalendarRecurrence) => onChange({ ...rule, freq, interval, ...patch });
  const toggleDay = (day: number) => {
    const next = days.includes(day) ? days.filter((other) => other !== day) : [...days, day];
    // It has to fall on some day.
    if (next.length) change({ by_weekday: next.sort((a, b) => a - b) });
  };
  return (
    <>
      <InspectorRow>
        <div className="flex min-w-0 items-center gap-1 px-1.5">
          <Text size="control" tone="muted">
            Every
          </Text>
          <Stepper
            label="Repeat every"
            size="sm"
            value={interval}
            min={1}
            max={99}
            onChange={(next) => change({ interval: next })}
          />
          <DropdownMenu>
            <MenuTrigger
              size="sm"
              label="Repeats by"
              value={`${units[freq]}${interval === 1 ? "" : "s"}`}
            />
            <DropdownMenuContent align="start" width="sm">
              <MenuRadioGroup
                value={freq}
                onValueChange={(next) => change({ freq: next as Freq, by_weekday: undefined })}
              >
                {(Object.keys(units) as Freq[]).map((each) => (
                  <MenuRadioItem
                    key={each}
                    value={each}
                    label={`${units[each]}${interval === 1 ? "" : "s"}`}
                  />
                ))}
              </MenuRadioGroup>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      </InspectorRow>
      {freq === "weekly" ? (
        <InspectorRow>
          <div role="group" aria-label="Repeats on" className="flex">
            {Array.from({ length: 7 }, (_, index) => (weekStart + index) % 7).map((day) => (
              <Button
                key={day}
                variant="quiet"
                size="sm"
                aria-label={longDay.format(dayOfWeek(day))}
                aria-pressed={days.includes(day)}
                onClick={() => toggleDay(day)}
              >
                {shortDay.format(dayOfWeek(day))}
              </Button>
            ))}
          </div>
        </InspectorRow>
      ) : null}
      <InspectorRow>
        <Text size="control" tone="muted" className="px-1.5">
          Until
        </Text>
        <DateButton
          label="Last repeat"
          value={until}
          empty="Forever"
          min={first}
          onChange={(day) => change({ until: wallTimeToIso(day, "23:59", timezone) })}
        />
        {until ? (
          <IconButton
            label="Clear the last repeat"
            size="sm"
            onClick={() => change({ until: null })}
          >
            <X />
          </IconButton>
        ) : null}
      </InspectorRow>
    </>
  );
}
