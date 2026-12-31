import {
  CalendarPlus,
  ChevronDown,
  ChevronLeft,
  ChevronRight,
  ChevronUp,
  PanelRight,
  Search,
  SlidersHorizontal,
} from "lucide-react";
import {
  Button,
  ChoiceGroup,
  DatePickerMenu,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  FramedBar,
  IconButton,
  MenuCheckItem,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuSubmenu,
  MenuTrigger,
  Popover,
  PopoverContent,
  Text,
  type ChoiceGroupOption,
  type DayString,
} from "@misty-ui/desktop";
import { dayCounts, hourSizes, stepFrom, type CalendarLook } from "./calendarView";

type ViewChoice = CalendarLook["view"];

/** The calendar's bar: date and navigation on the left, view switcher centered, actions on the right. */
export function CalendarBar({
  look,
  day,
  today,
  title,
  week,
  picksDate,
  onPicksDate,
  go,
  onLook,
  onNew,
  onSearch,
  onOpenSettings,
  onShortcuts,
}: {
  look: CalendarLook;
  day: DayString;
  today: DayString;
  /** Active month and year shown at the start of the bar. */
  title: string;
  /** The week's number, when it is shown. */
  week: string;
  /** Whether the title's menu, which goes to any date, is open. */
  picksDate: boolean;
  onPicksDate(open: boolean): void;
  go(day: DayString, view?: Partial<CalendarLook>): void;
  onLook(change: Partial<CalendarLook>): void;
  onNew(): void;
  /** Shown when sidebar search isn't visible (collapsed sidebar or touch). */
  onSearch?: () => void;
  onOpenSettings(): void;
  onShortcuts(): void;
}) {
  const month = look.view === "month";
  const unit = look.view === "days" ? "days" : look.view;
  const viewOptions: ChoiceGroupOption<ViewChoice>[] = [
    { value: "day", label: "Day", shortcut: "D" },
    { value: "week", label: "Week", shortcut: "W" },
    { value: "month", label: "Month", shortcut: "M" },
    ...(look.view === "days" ? [{ value: "days" as const, label: `${look.count} days` }] : []),
  ];
  return (
    <FramedBar
      aria-label="Calendar"
      start={
        <>
          <h1 className="m-0 shrink-0 text-body">
            <Popover open={picksDate} onOpenChange={onPicksDate}>
              <MenuTrigger heading kind="popover" label="Go to a date" value={title} />
              <PopoverContent kind="flush" align="start" aria-label="Go to a date">
                <DatePickerMenu
                  required
                  label="Day"
                  placeholder="Go to a date…"
                  value={day}
                  weekStart={look.weekStart}
                  onChange={(picked) => {
                    onPicksDate(false);
                    if (picked) go(picked);
                  }}
                />
              </PopoverContent>
            </Popover>
          </h1>
          {week ? (
            <Text size="control" tone="muted" className="shrink-0">
              {week}
            </Text>
          ) : null}
          <div className="flex items-center gap-0.5 pl-1">
            <IconButton label={`Previous ${unit}`} onClick={() => go(stepFrom(look, day, -1))}>
              {month ? <ChevronUp /> : <ChevronLeft />}
            </IconButton>
            <Button variant="secondary" onClick={() => go(today)}>
              Today
            </Button>
            <IconButton label={`Next ${unit}`} onClick={() => go(stepFrom(look, day, 1))}>
              {month ? <ChevronDown /> : <ChevronRight />}
            </IconButton>
          </div>
        </>
      }
      center={
        <ChoiceGroup
          label="Calendar view"
          value={look.view}
          options={viewOptions}
          onChange={(view) => go(day, { view })}
        />
      }
    >
      {onSearch ? (
        <IconButton label="Search the calendar" onClick={onSearch}>
          <Search />
        </IconButton>
      ) : null}
      <Button variant="primary" icon={CalendarPlus} aria-label="New item" onClick={onNew}>
        New
      </Button>
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <IconButton label="View options">
            <SlidersHorizontal />
          </IconButton>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" width="md">
          <MenuSubmenu label="Number of days" width="sm">
            <MenuRadioGroup
              value={look.view === "days" ? String(look.count) : ""}
              onValueChange={(count) => go(day, { view: "days", count: Number(count) })}
            >
              {dayCounts.map((count) => (
                <MenuRadioItem key={count} value={String(count)} label={`${count} days`} />
              ))}
            </MenuRadioGroup>
          </MenuSubmenu>
          <MenuSubmenu
            label="Hour height"
            width="sm"
            disabled={month}
            reason="A month has no hours"
          >
            <MenuRadioGroup
              value={look.hourSize}
              onValueChange={(value) => {
                const size = hourSizes.find((choice) => choice.value === value);
                if (size) onLook({ hourSize: size.value });
              }}
            >
              {hourSizes.map(({ value, label }) => (
                <MenuRadioItem key={value} value={value} label={label} />
              ))}
            </MenuRadioGroup>
          </MenuSubmenu>
          <MenuSeparator />
          <MenuCheckItem
            label="Weekends"
            checked={look.weekends}
            onCheckedChange={(weekends) => onLook({ weekends })}
          />
          <MenuCheckItem
            label="Week numbers"
            checked={look.weekNumbers}
            onCheckedChange={(weekNumbers) => onLook({ weekNumbers })}
          />
          <MenuCheckItem
            label="Shade unusable hours"
            checked={look.shadeHours}
            onCheckedChange={(shadeHours) => onLook({ shadeHours })}
          />
          <MenuSeparator />
          <MenuItem label="Keyboard shortcuts" shortcut="?" onSelect={onShortcuts} />
          <MenuItem label="Calendar settings" onSelect={onOpenSettings} />
        </DropdownMenuContent>
      </DropdownMenu>
      {look.panel ? null : (
        <IconButton label="Show details" onClick={() => onLook({ panel: true })}>
          <PanelRight />
        </IconButton>
      )}
    </FramedBar>
  );
}
