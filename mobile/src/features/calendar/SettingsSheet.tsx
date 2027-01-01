import type { CalendarSettingsRecord } from "@misty/core/calendar/calendarTypes";
import {
  BottomSheet,
  Button,
  ButtonPair,
  Field,
  GroupRow,
  Notice,
  RowGroup,
  SectionHeading,
  Stepper,
  SwitchRow,
  TimeGrid,
} from "@misty-ui/mobile";
import { Fragment, useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { useCalendar } from "@/state/calendarStore";
import { phoneWord } from "@/app/shell/thisPhone";
import { phoneTimezone } from "./dayPlan";

const weekdays = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const fromMonday = [1, 2, 3, 4, 5, 6, 0];

type Hours = { on: boolean; start: string; end: string };
const formOf = (settings: CalendarSettingsRecord) => ({
  timezone: settings.timezone,
  days: weekdays.map((_, day): Hours => {
    const window = settings.usable_hours.find((item) => item.day === day);
    return { on: Boolean(window), start: window?.start ?? "09:00", end: window?.end ?? "18:00" };
  }),
  longest: settings.max_session_minutes,
  reminder: settings.reminder_minutes_before,
});

/** When Bots may plan work for me, and when I am reminded. */
export function SettingsSheet({ open, onClose }: { open: boolean; onClose: () => void }) {
  const { settings, saveSettings } = useCalendar();
  const [form, setForm] = useState(() => formOf(settings));
  const [picker, setPicker] = useState<string>();
  const { doing, problem, setProblem, run } = useDoing();
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setForm(formOf(settings));
      setPicker(undefined);
      setProblem(undefined);
    }
  }
  const change = (edit: Partial<typeof form>) => setForm((now) => ({ ...now, ...edit }));
  const changeDay = (day: number, edit: Partial<Hours>) =>
    change({ days: form.days.map((hours, at) => (at === day ? { ...hours, ...edit } : hours)) });

  const save = () =>
    run("save", async () => {
      const wrong = fromMonday.find(
        (day) => form.days[day]!.on && form.days[day]!.end <= form.days[day]!.start,
      );
      if (wrong !== undefined)
        throw new Error(`${weekdays[wrong]}: end time must be after start time.`);
      await saveSettings({
        timezone: form.timezone.trim() || "UTC",
        usable_hours: fromMonday.flatMap((day) =>
          form.days[day]!.on
            ? [{ day, start: form.days[day]!.start, end: form.days[day]!.end }]
            : [],
        ),
        max_session_minutes: form.longest,
        reminder_minutes_before: form.reminder,
      });
      onClose();
    });

  return (
    <BottomSheet
      full
      open={open}
      onClose={onClose}
      title="Usable hours and settings"
      footer={
        <ButtonPair className="px-3 pt-2">
          <Button
            size="lg"
            variant="quiet"
            label="Cancel"
            disabled={Boolean(doing)}
            onPress={onClose}
          />
          <Button
            size="lg"
            variant="primary"
            label="Save settings"
            busy={Boolean(doing)}
            onPress={() => void save()}
          />
        </ButtonPair>
      }
    >
      <View className="gap-4 pb-3">
        {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
        <View className="gap-2 px-3">
          <Field
            label="Timezone"
            autoCapitalize="none"
            autoCorrect={false}
            value={form.timezone}
            placeholder="America/Los_Angeles"
            onChangeText={(timezone) => change({ timezone })}
          />
          {form.timezone === phoneTimezone() ? null : (
            <Button
              label={`Use this ${phoneWord}'s, ${phoneTimezone()}`}
              className="self-start"
              onPress={() => change({ timezone: phoneTimezone() })}
            />
          )}
        </View>
        <SectionHeading title="Usable hours by weekday" />
        <RowGroup note="Work is only planned in these hours.">
          {fromMonday.map((day) => {
            const hours = form.days[day]!;
            const name = weekdays[day]!;
            return (
              <Fragment key={name}>
                <SwitchRow label={name} on={hours.on} onChange={(on) => changeDay(day, { on })} />
                {hours.on
                  ? (["start", "end"] as const).map((side) => {
                      const key = `${day}:${side}`;
                      return (
                        <Fragment key={side}>
                          <GroupRow
                            label={side === "start" ? "From" : "Until"}
                            value={hours[side]}
                            spoken={name}
                            onPress={() => setPicker((now) => (now === key ? undefined : key))}
                          />
                          {picker === key ? (
                            <View className="py-2">
                              <TimeGrid
                                value={hours[side]}
                                onPick={(clock) => changeDay(day, { [side]: clock })}
                              />
                            </View>
                          ) : null}
                        </Fragment>
                      );
                    })
                  : null}
              </Fragment>
            );
          })}
        </RowGroup>
        <View className="gap-1">
          <Stepper
            label="Max session length, in minutes"
            value={form.longest}
            min={15}
            max={240}
            step={15}
            onChange={(longest) => change({ longest })}
          />
          <Stepper
            label="Reminder lead time, in minutes"
            value={form.reminder}
            min={0}
            max={180}
            step={5}
            onChange={(reminder) => change({ reminder })}
          />
        </View>
      </View>
    </BottomSheet>
  );
}
