import type { ReactNode } from "react";
import { ChevronDown, ChevronLeft, ChevronRight, ChevronUp, PanelRight } from "lucide-react";
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  FramedBar,
  IconButton,
  MenuCheckItem,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuSubmenu,
  MenuTrigger,
  type DayString,
} from "@misty/ui";
import { dayCounts, stepFrom, type CalendarLook } from "./calendar_view";

const viewNames = { day: "Day", week: "Week", month: "Month" } as const;

/** The calendar's bar: which view it is in, Today, and the way to the days before and after. */
export function CalendarBar({
  look,
  day,
  today,
  start,
  go,
  onLook,
  onOpenSettings,
}: {
  look: CalendarLook;
  day: DayString;
  today: DayString;
  /** What leads the bar while the sidebar, which has it otherwise, is hidden. */
  start?: ReactNode;
  go(day: DayString, view?: Partial<CalendarLook>): void;
  onLook(change: Partial<CalendarLook>): void;
  onOpenSettings(): void;
}) {
  const month = look.view === "month";
  const viewName =
    look.view === "days" ? `${look.count} days` : viewNames[look.view as keyof typeof viewNames];
  const unit = look.view === "days" ? "days" : look.view;
  return (
    <FramedBar aria-label="Calendar" start={start}>
      <DropdownMenu>
        <MenuTrigger variant="secondary" label="Calendar view" value={viewName} />
        <DropdownMenuContent align="end" width="md">
          <MenuRadioGroup
            value={look.view}
            onValueChange={(view) => go(day, { view: view as CalendarLook["view"] })}
          >
            <MenuRadioItem value="day" label="Day" />
            <MenuRadioItem value="week" label="Week" />
            <MenuRadioItem value="month" label="Month" />
          </MenuRadioGroup>
          <MenuSeparator />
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
          <MenuSeparator />
          <MenuSubmenu label="View settings">
            <MenuCheckItem
              label="Weekends"
              checked={look.weekends}
              onCheckedChange={(weekends) => onLook({ weekends })}
            />
            <MenuCheckItem
              label="Shade unusable hours"
              checked={look.shadeHours}
              onCheckedChange={(shadeHours) => onLook({ shadeHours })}
            />
            <MenuSeparator />
            <MenuItem label="Calendar settings" onSelect={onOpenSettings} />
          </MenuSubmenu>
        </DropdownMenuContent>
      </DropdownMenu>
      <Button variant="secondary" onClick={() => go(today)}>
        Today
      </Button>
      <div className="flex items-center">
        <IconButton label={`Previous ${unit}`} onClick={() => go(stepFrom(look, day, -1))}>
          {month ? <ChevronUp /> : <ChevronLeft />}
        </IconButton>
        <IconButton label={`Next ${unit}`} onClick={() => go(stepFrom(look, day, 1))}>
          {month ? <ChevronDown /> : <ChevronRight />}
        </IconButton>
      </div>
      {look.panel ? null : (
        <IconButton label="Show details" onClick={() => onLook({ panel: true })}>
          <PanelRight />
        </IconButton>
      )}
    </FramedBar>
  );
}
