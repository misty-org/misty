import type { BotRecord } from "@misty/work/bots/bot_identity";
import type { BotScheduleRecord } from "@misty/work/bots/bot_records";
import { NEW_SCHEDULE_CRON } from "@misty/work/bots/schedules";
import { cronOf, timeOfCron, WEEK_DAYS, whenText, type ScheduleEvery, type ScheduleTime } from "@misty/work/bots/schedule_times";
import { BottomSheet, Button, ButtonPair, ChoiceGroup, Field, Notice, OptionRow, SectionHeading, Stepper, Text } from "@misty/ui-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { useBots } from "@/model/bot_store";

const every: { value: ScheduleEvery; label: string }[] = [
  { value: "hour", label: "Hourly" },
  { value: "day", label: "Daily" },
  { value: "weekdays", label: "Weekdays" },
  { value: "week", label: "Weekly" },
];
const zone = () => Intl.DateTimeFormat().resolvedOptions().timeZone;

const formOf = (schedule?: BotScheduleRecord) => ({
  name: schedule?.name ?? "",
  prompt: schedule?.prompt ?? "",
  cron: schedule?.cron ?? NEW_SCHEDULE_CRON,
});

/** Makes a schedule, or changes one. Its times are picked; one the phone can't show as a time keeps its cron line. */
export function ScheduleSheet({ bot, schedule, open, onClose }: { bot: BotRecord; schedule?: BotScheduleRecord; open: boolean; onClose: () => void }) {
  const [form, setForm] = useState(() => formOf(schedule));
  const [wasOpen, setWasOpen] = useState(open);
  const { doing, problem, setProblem, run } = useDoing();
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setForm(formOf(schedule));
      setProblem(undefined);
    }
  }
  const time = timeOfCron(form.cron);
  const change = (edit: Partial<typeof form>) => setForm({ ...form, ...edit });
  const pick = (edit: Partial<ScheduleTime>) => time && change({ cron: cronOf({ ...time, ...edit }) });
  const save = () =>
    run("save", async () => {
      await useBots.getState().saveSchedule(bot, {
        ...form,
        id: schedule?.id,
        timezone: schedule?.timezone ?? zone(),
        retryLimit: schedule?.retryLimit ?? 1,
        missedRunPolicy: schedule?.missedRunPolicy ?? "run_once",
        enabled: schedule?.enabled ?? true,
      });
      onClose();
    });
  return (
    <BottomSheet
      full
      open={open}
      onClose={onClose}
      title={schedule ? "Edit schedule" : "New schedule"}
      footer={
        <ButtonPair className="px-3 pt-2">
          <Button size="lg" variant="quiet" label="Cancel" onPress={onClose} />
          <Button size="lg" variant="primary" label="Save" busy={Boolean(doing)} disabled={!form.name.trim() || !form.prompt.trim() || !form.cron.trim()} onPress={() => void save()} />
        </ButtonPair>
      }
    >
      <View className="gap-3 px-3 pb-1">
        {problem ? <Notice tone="error" message={problem} /> : null}
        <Field label="Name" value={form.name} onChangeText={(name) => change({ name })} />
        <Field multiline label="What should the Bot do?" value={form.prompt} onChangeText={(prompt) => change({ prompt })} className="min-h-24" />
      </View>
      <SectionHeading title="When" />
      {time ? (
        <View className="gap-1 pb-2">
          <View className="px-3"><ChoiceGroup label="How often" value={time.every} options={every} onChange={(value) => pick({ every: value })} /></View>
          {time.every === "hour" ? null : <Stepper label="Hour" value={time.hour} min={0} max={23} onChange={(hour) => pick({ hour })} />}
          <Stepper label="Minute" value={time.minute} min={0} max={59} step={5} onChange={(minute) => pick({ minute })} />
          <Text size="meta" tone="muted" className="px-4">{`${whenText(form.cron)}, ${schedule?.timezone ?? zone()}`}</Text>
          {time.every === "week" ? (
            <View accessibilityRole="radiogroup" accessibilityLabel="Day">
              <SectionHeading title="Day" />
              {WEEK_DAYS.map((label, day) => <OptionRow key={label} label={label} selected={day === time.day} onPress={() => pick({ day })} />)}
            </View>
          ) : null}
        </View>
      ) : (
        <View className="px-3 pb-2">
          <Field
            label="Cron"
            autoCapitalize="none"
            autoCorrect={false}
            value={form.cron}
            onChangeText={(cron) => change({ cron })}
            hint="This time was written by hand on a computer."
          />
        </View>
      )}
    </BottomSheet>
  );
}
