import { useEffect, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FieldError,
  Input,
  OptionSelect,
  Stepper,
  Switch,
  Text,
} from "@misty/ui";
import type { CalendarSettingsRecord, UsableHourWindow } from "@misty/work/calendar/calendar_types";
import type { UpdateCalendarSettingsInput } from "./api/calendar_api";
import { DEFAULT_CALENDAR_SETTINGS } from "./calendar_grid_adapter";
import { errorText } from "@/shared/lib/format";

const WEEKDAYS: ReadonlyArray<{ day: number; label: string }> = [
  { day: 1, label: "Monday" },
  { day: 2, label: "Tuesday" },
  { day: 3, label: "Wednesday" },
  { day: 4, label: "Thursday" },
  { day: 5, label: "Friday" },
  { day: 6, label: "Saturday" },
  { day: 0, label: "Sunday" },
];

const HOUR_OPTIONS = Array.from({ length: 24 }, (_, hour) => {
  const value = `${String(hour).padStart(2, "0")}:00`;
  return { value, label: value };
});

interface DayDraft {
  enabled: boolean;
  start: string;
  end: string;
}

function buildDayDrafts(windows: readonly UsableHourWindow[]): Record<number, DayDraft> {
  const result: Record<number, DayDraft> = {};
  for (const { day } of WEEKDAYS) {
    const match = windows.find((entry) => entry.day === day);
    result[day] = match
      ? { enabled: true, start: match.start, end: match.end }
      : { enabled: false, start: "09:00", end: "18:00" };
  }
  return result;
}

export function CalendarSettingsDialog(props: {
  open: boolean;
  settings: CalendarSettingsRecord | null;
  saving: boolean;
  onClose: () => void;
  onSave: (input: UpdateCalendarSettingsInput) => Promise<void>;
}) {
  const source = props.settings ?? DEFAULT_CALENDAR_SETTINGS;
  const [timezone, setTimezone] = useState(source.timezone);
  const [days, setDays] = useState<Record<number, DayDraft>>(() =>
    buildDayDrafts(source.usable_hours),
  );
  const [maxSessionMinutes, setMaxSessionMinutes] = useState(source.max_session_minutes);
  const [reminderMinutes, setReminderMinutes] = useState(source.reminder_minutes_before);
  const [error, setError] = useState("");

  useEffect(() => {
    if (!props.open) return;
    setTimezone(source.timezone);
    setDays(buildDayDrafts(source.usable_hours));
    setMaxSessionMinutes(source.max_session_minutes);
    setReminderMinutes(source.reminder_minutes_before);
    setError("");
  }, [props.open, source]);

  const submit = async () => {
    const usableHours: UsableHourWindow[] = [];
    for (const { day, label } of WEEKDAYS) {
      const entry = days[day];
      if (!entry?.enabled) continue;
      if (entry.end <= entry.start) {
        setError(`${label}: end time must be after start time.`);
        return;
      }
      usableHours.push({ day, start: entry.start, end: entry.end });
    }
    setError("");
    try {
      await props.onSave({
        timezone: timezone.trim() || "UTC",
        usable_hours: usableHours,
        max_session_minutes: maxSessionMinutes,
        reminder_minutes_before: reminderMinutes,
      });
      props.onClose();
    } catch (reason) {
      setError(errorText(reason));
    }
  };

  return (
    <Dialog open={props.open} onOpenChange={(open) => !open && !props.saving && props.onClose()}>
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>Usable hours and calendar settings</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid gap-4">
          <Field label="Timezone">
            <Input
              value={timezone}
              placeholder="America/Los_Angeles"
              disabled={props.saving}
              onChange={(event) => setTimezone(event.target.value)}
            />
          </Field>

          <div className="grid gap-2">
            <Text size="meta" weight="medium" tone="bright">
              Usable hours by weekday
            </Text>
            {WEEKDAYS.map(({ day, label }) => {
              const entry = days[day] ?? { enabled: false, start: "09:00", end: "18:00" };
              return (
                <div key={day} className="grid grid-cols-[8rem_auto_1fr_1fr] items-center gap-2">
                  <Text size="control" tone="default">
                    {label}
                  </Text>
                  <Switch
                    aria-label={`${label} usable hours`}
                    checked={entry.enabled}
                    disabled={props.saving}
                    onCheckedChange={(checked) =>
                      setDays((prev) => ({ ...prev, [day]: { ...entry, enabled: checked } }))
                    }
                  />
                  <OptionSelect
                    aria-label={`${label} start`}
                    disabled={!entry.enabled || props.saving}
                    value={entry.start}
                    onValueChange={(value) =>
                      setDays((prev) => ({ ...prev, [day]: { ...entry, start: value } }))
                    }
                    options={HOUR_OPTIONS}
                  />
                  <OptionSelect
                    aria-label={`${label} end`}
                    disabled={!entry.enabled || props.saving}
                    value={entry.end}
                    onValueChange={(value) =>
                      setDays((prev) => ({ ...prev, [day]: { ...entry, end: value } }))
                    }
                    options={HOUR_OPTIONS}
                  />
                </div>
              );
            })}
          </div>

          <div className="grid grid-cols-2 gap-4">
            <Field label="Max session length">
              <Stepper
                label="Max session length"
                value={maxSessionMinutes}
                min={15}
                max={240}
                step={15}
                unit="min"
                disabled={props.saving}
                onChange={setMaxSessionMinutes}
              />
            </Field>
            <Field label="Reminder lead time">
              <Stepper
                label="Reminder lead time"
                value={reminderMinutes}
                min={0}
                max={180}
                step={5}
                unit="min"
                disabled={props.saving}
                onChange={setReminderMinutes}
              />
            </Field>
          </div>

          <FieldError message={error} />
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={props.saving} onClick={props.onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={props.saving} onClick={() => void submit()}>
            Save settings
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
