import { useEffect, useRef, useState } from "react";
import {
  Dialog,
  DialogBody,
  DialogContent,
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
import { failed } from "./CalendarSidePanel";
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

interface SettingsForm {
  timezone: string;
  days: Record<number, DayDraft>;
  maxSessionMinutes: number;
  reminderMinutes: number;
}

function formOf(settings: CalendarSettingsRecord): SettingsForm {
  return {
    timezone: settings.timezone,
    days: buildDayDrafts(settings.usable_hours),
    maxSessionMinutes: settings.max_session_minutes,
    reminderMinutes: settings.reminder_minutes_before,
  };
}

function isTimezone(name: string): boolean {
  try {
    new Intl.DateTimeFormat("en-US", { timeZone: name });
    return true;
  } catch {
    return false;
  }
}

/** What the form saves, or what is wrong with it. */
function inputOf(form: SettingsForm): UpdateCalendarSettingsInput | string {
  const timezone = form.timezone.trim();
  if (!timezone || !isTimezone(timezone)) return "Enter a time zone such as America/Los_Angeles.";
  const usableHours: UsableHourWindow[] = [];
  for (const { day, label } of WEEKDAYS) {
    const entry = form.days[day];
    if (!entry?.enabled) continue;
    if (entry.end <= entry.start) return `${label}: end time must be after start time.`;
    usableHours.push({ day, start: entry.start, end: entry.end });
  }
  return {
    timezone,
    usable_hours: usableHours,
    max_session_minutes: form.maxSessionMinutes,
    reminder_minutes_before: form.reminderMinutes,
  };
}

/** How long changes pause before they are saved, in milliseconds. */
const SAVE_AFTER = 500;

/** The hours work is planned in and the calendar's other settings. Every change saves itself. */
export function CalendarSettingsDialog(props: {
  open: boolean;
  settings: CalendarSettingsRecord | null;
  onClose: () => void;
  onSave: (input: UpdateCalendarSettingsInput) => Promise<unknown>;
}) {
  const [form, setForm] = useState(() => formOf(props.settings ?? DEFAULT_CALENDAR_SETTINGS));
  const [error, setError] = useState("");
  const unsaved = useRef<SettingsForm | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const saves = useRef<Promise<unknown>>(Promise.resolve());
  const latest = useRef(props);
  latest.current = props;

  useEffect(() => {
    if (!props.open) return;
    setForm(formOf(latest.current.settings ?? DEFAULT_CALENDAR_SETTINGS));
    setError("");
  }, [props.open]);

  const [save] = useState(() => () => {
    clearTimeout(timer.current);
    const next = unsaved.current;
    unsaved.current = null;
    const input = next && inputOf(next);
    if (!input) return;
    if (typeof input === "string") {
      setError(input);
      return;
    }
    // One after another, since each replaces all the settings.
    saves.current = saves.current
      .then(() => latest.current.onSave(input))
      .catch((reason: unknown) => {
        if (latest.current.open) setError(errorText(reason));
        else failed(reason);
      });
  });
  useEffect(() => save, [save]);

  const change = (patch: Partial<SettingsForm>) => {
    const next = { ...form, ...patch };
    setForm(next);
    setError("");
    unsaved.current = next;
    clearTimeout(timer.current);
    // A time zone is typed, so it is saved when it is left.
    if (!("timezone" in patch)) timer.current = setTimeout(save, SAVE_AFTER);
  };
  const changeDay = (day: number, entry: DayDraft) =>
    change({ days: { ...form.days, [day]: entry } });
  const close = () => {
    save();
    props.onClose();
  };

  return (
    <Dialog open={props.open} onOpenChange={(open) => !open && close()}>
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>Usable hours and calendar settings</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid gap-4">
          <Field label="Timezone">
            <Input
              value={form.timezone}
              placeholder="America/Los_Angeles"
              onChange={(event) => change({ timezone: event.target.value })}
              onBlur={save}
              onKeyDown={(event) => {
                if (event.key === "Enter") save();
              }}
            />
          </Field>

          <div className="grid gap-2">
            <Text size="meta" weight="medium" tone="bright">
              Usable hours by weekday
            </Text>
            {WEEKDAYS.map(({ day, label }) => {
              const entry = form.days[day] ?? { enabled: false, start: "09:00", end: "18:00" };
              return (
                <div key={day} className="grid grid-cols-[8rem_auto_1fr_1fr] items-center gap-2">
                  <Text size="control" tone="default">
                    {label}
                  </Text>
                  <Switch
                    aria-label={`${label} usable hours`}
                    checked={entry.enabled}
                    onCheckedChange={(checked) => changeDay(day, { ...entry, enabled: checked })}
                  />
                  <OptionSelect
                    aria-label={`${label} start`}
                    disabled={!entry.enabled}
                    value={entry.start}
                    onValueChange={(value) => changeDay(day, { ...entry, start: value })}
                    options={HOUR_OPTIONS}
                  />
                  <OptionSelect
                    aria-label={`${label} end`}
                    disabled={!entry.enabled}
                    value={entry.end}
                    onValueChange={(value) => changeDay(day, { ...entry, end: value })}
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
                value={form.maxSessionMinutes}
                min={15}
                max={240}
                step={15}
                unit="min"
                onChange={(maxSessionMinutes) => change({ maxSessionMinutes })}
              />
            </Field>
            <Field label="Reminder lead time">
              <Stepper
                label="Reminder lead time"
                value={form.reminderMinutes}
                min={0}
                max={180}
                step={5}
                unit="min"
                onChange={(reminderMinutes) => change({ reminderMinutes })}
              />
            </Field>
          </div>

          <FieldError message={error} />
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}
