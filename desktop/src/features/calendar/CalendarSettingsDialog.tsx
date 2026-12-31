import { useEffect, useRef, useState } from "react";
import { Plus, X } from "lucide-react";
import {
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  Field,
  FieldError,
  IconButton,
  OptionSelect,
  SearchablePicker,
  Stepper,
  Switch,
  Text,
} from "@misty-ui/desktop";
import type { CalendarSettingsRecord, UsableHourWindow } from "@misty/work/calendar/calendarTypes";
import type { UpdateCalendarSettingsInput } from "./api/calendarApi";
import { failed } from "./CalendarSidePanel";
import { DEFAULT_CALENDAR_SETTINGS } from "./calendarGridAdapter";
import { errorText } from "@/shared/lib/format";
import { clocks, mostZones, weekStarts, type CalendarLook } from "./calendarView";
import { timeZoneOptions, zoneName } from "./timeZones";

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

/** What the form saves, or what is wrong with it. */
function inputOf(form: SettingsForm): UpdateCalendarSettingsInput | string {
  const usableHours: UsableHourWindow[] = [];
  for (const { day, label } of WEEKDAYS) {
    const entry = form.days[day];
    if (!entry?.enabled) continue;
    if (entry.end <= entry.start) return `${label}: end time must be after start time.`;
    usableHours.push({ day, start: entry.start, end: entry.end });
  }
  return {
    timezone: form.timezone,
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
  /** How the calendar looks on this device. */
  look: CalendarLook;
  onLook: (change: Partial<CalendarLook>) => void;
  onClose: () => void;
  onSave: (input: UpdateCalendarSettingsInput) => Promise<unknown>;
}) {
  const [form, setForm] = useState(() => formOf(props.settings ?? DEFAULT_CALENDAR_SETTINGS));
  const [error, setError] = useState("");
  const { zones } = props.look;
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
    timer.current = setTimeout(save, SAVE_AFTER);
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
          <div className="grid grid-cols-2 gap-4">
            <Field label="Time zone">
              <SearchablePicker
                variant="field"
                label="Time zone"
                options={timeZoneOptions(form.timezone)}
                value={form.timezone}
                searchLabel="Search time zones"
                emptyLabel="No time zones match"
                onPick={(timezone) => change({ timezone })}
              />
            </Field>
            <Field label="Also show">
              <div className="flex min-w-0 flex-col items-start gap-1">
                {zones.map((zone) => (
                  <div key={zone} className="flex items-center">
                    <Text size="control">{zoneName(zone)}</Text>
                    <IconButton
                      label={`Remove ${zoneName(zone)}`}
                      size="sm"
                      onClick={() =>
                        props.onLook({ zones: zones.filter((other) => other !== zone) })
                      }
                    >
                      <X />
                    </IconButton>
                  </div>
                ))}
                {zones.length < mostZones ? (
                  <SearchablePicker
                    label="Add a time zone"
                    icon={Plus}
                    options={timeZoneOptions().filter(
                      ({ value }) => value !== form.timezone && !zones.includes(value),
                    )}
                    value={null}
                    searchLabel="Search time zones"
                    emptyLabel="No time zones match"
                    onPick={(zone) => props.onLook({ zones: [...zones, zone] })}
                  />
                ) : null}
              </div>
            </Field>
            <Field label="Week starts on">
              <OptionSelect
                aria-label="Week starts on"
                value={String(props.look.weekStart)}
                onValueChange={(value) => {
                  const day = weekStarts.find((choice) => String(choice.value) === value);
                  if (day) props.onLook({ weekStart: day.value });
                }}
                options={weekStarts.map(({ value, label }) => ({ value: String(value), label }))}
              />
            </Field>
            <Field label="Time format">
              <OptionSelect
                aria-label="Time format"
                value={props.look.clock}
                onValueChange={(value) => {
                  const clock = clocks.find((choice) => choice.value === value);
                  if (clock) props.onLook({ clock: clock.value });
                }}
                options={clocks}
              />
            </Field>
          </div>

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
