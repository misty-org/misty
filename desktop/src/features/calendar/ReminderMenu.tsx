import {
  DropdownMenu,
  DropdownMenuContent,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuTrigger,
  formatShortDuration,
} from "@misty-ui/desktop";
import { REMIND_AS_SET } from "@misty/core/calendar/calendarTypes";

const choices = [5, 10, 15, 30, 60, 120, 24 * 60, 2 * 24 * 60, 7 * 24 * 60];

const words = (minutes: number) => {
  if (minutes <= 0) return "No reminder";
  const days = minutes / (24 * 60);
  if (Number.isInteger(days)) return `Remind ${days === 1 ? "a day" : `${days} days`} before`;
  return `Remind ${formatShortDuration(minutes)} before`;
};

/** When an item is announced: as the settings say, or at a time of its own. */
export function ReminderMenu({
  value,
  asSet,
  onChange,
  onOpenSettings,
}: {
  value: number;
  /** How long before every item the settings say. */
  asSet: number;
  onChange(minutes: number): void;
  onOpenSettings(): void;
}) {
  const own = value !== REMIND_AS_SET;
  // One set by an agent can be any number of minutes.
  const shown = own && value > 0 && !choices.includes(value) ? [...choices, value] : choices;
  return (
    <DropdownMenu>
      <MenuTrigger size="sm" chevron={false} label="Reminder" value={words(own ? value : asSet)} />
      <DropdownMenuContent align="start" width="md">
        <MenuRadioGroup value={String(value)} onValueChange={(next) => onChange(Number(next))}>
          <MenuRadioItem
            value={String(REMIND_AS_SET)}
            label={asSet > 0 ? `As in settings, ${formatShortDuration(asSet)}` : "As in settings"}
          />
          <MenuRadioItem value="0" label="No reminder" />
          {[...shown]
            .sort((a, b) => a - b)
            .map((minutes) => (
              <MenuRadioItem key={minutes} value={String(minutes)} label={words(minutes)} />
            ))}
        </MenuRadioGroup>
        <MenuSeparator />
        <MenuItem label="Calendar settings" onSelect={onOpenSettings} />
      </DropdownMenuContent>
    </DropdownMenu>
  );
}
