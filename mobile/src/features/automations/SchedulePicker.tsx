import {
  cronFromFriendly,
  nextScheduleRuns,
  validateCron,
  WEEK_DAYS,
  whenText,
  type FriendlySchedule,
} from "@misty/agent-kit/bots/scheduleTimes";
import {
  ChoiceGroup,
  Field,
  OptionRow,
  PropertyChip,
  Stepper,
  Text,
  TimeGrid,
} from "@misty-ui/mobile";
import { useState } from "react";
import { View } from "react-native";

const kinds = [
  { value: "interval", label: "Every so often" },
  { value: "daily", label: "Every day" },
  { value: "weekdays", label: "Chosen days" },
  { value: "month_day", label: "Every month" },
  { value: "raw", label: "Cron" },
] as const;
type Kind = (typeof kinds)[number]["value"];

const kindOf = (schedule: FriendlySchedule): Kind =>
  schedule.kind === "every_minutes" || schedule.kind === "every_hours" ? "interval" : schedule.kind;
const two = (value: number) => String(value).padStart(2, "0");

/** The next three times, as the phone writes them. */
export function nextRuns(cron: string, timezone: string) {
  try {
    const shown = new Intl.DateTimeFormat(undefined, {
      timeZone: timezone,
      weekday: "short",
      month: "short",
      day: "numeric",
      hour: "2-digit",
      minute: "2-digit",
    });
    return nextScheduleRuns(cron, { count: 3, timezone }).map((date) => shown.format(date));
  } catch {
    return [];
  }
}

/** When an automation runs, in the same choices as on a computer. */
export function SchedulePicker({
  value,
  onChange,
}: {
  value: FriendlySchedule;
  onChange: (value: FriendlySchedule) => void;
}) {
  // The time picked for one kind stays when another kind is tried.
  const [clock, setClock] = useState({ hour: 9, minute: 0 });
  const at = "hour" in value ? { hour: value.hour, minute: value.minute } : clock;
  const checked = value.kind === "raw" ? validateCron(value.cron) : undefined;

  const pickKind = (kind: Kind) => {
    if (kind === "interval") onChange({ kind: "every_minutes", interval: 30 });
    else if (kind === "daily") onChange({ kind, ...at });
    else if (kind === "weekdays") onChange({ kind, days: [1, 2, 3, 4, 5], ...at });
    else if (kind === "month_day") onChange({ kind, dayOfMonth: 1, ...at });
    else onChange({ kind, cron: cronFromFriendly(value) });
  };

  return (
    <View className="gap-3">
      <View accessibilityRole="radiogroup" accessibilityLabel="How often">
        {kinds.map((kind) => (
          <OptionRow
            key={kind.value}
            label={kind.label}
            selected={kind.value === kindOf(value)}
            onPress={() => pickKind(kind.value)}
          />
        ))}
      </View>
      {value.kind === "every_minutes" || value.kind === "every_hours" ? (
        <View className="gap-2">
          <View className="px-3">
            <ChoiceGroup
              label="Unit"
              value={value.kind}
              options={[
                { value: "every_minutes", label: "Minutes" },
                { value: "every_hours", label: "Hours" },
              ]}
              onChange={(kind) =>
                onChange(
                  kind === "every_minutes"
                    ? { kind, interval: 30 }
                    : { kind: "every_hours", interval: 1, minute: 0 },
                )
              }
            />
          </View>
          <Stepper
            label="Every"
            value={value.interval}
            min={1}
            max={value.kind === "every_minutes" ? 59 : 23}
            step={1}
            onChange={(interval) => onChange({ ...value, interval })}
          />
        </View>
      ) : null}
      {value.kind === "weekdays" ? (
        <View className="flex-row flex-wrap gap-2 px-3">
          {[1, 2, 3, 4, 5, 6, 0].map((day) => {
            const on = value.days.includes(day);
            const name = WEEK_DAYS[day] ?? "";
            return (
              <PropertyChip
                key={name}
                label="Day"
                value={name}
                selected={on}
                onPress={() =>
                  onChange({
                    ...value,
                    days: on
                      ? value.days.filter((item) => item !== day)
                      : [...value.days, day].sort(),
                  })
                }
              />
            );
          })}
        </View>
      ) : null}
      {value.kind === "month_day" ? (
        <Stepper
          label="Day of the month"
          value={value.dayOfMonth}
          min={1}
          max={31}
          step={1}
          onChange={(dayOfMonth) => onChange({ ...value, dayOfMonth })}
        />
      ) : null}
      {"hour" in value ? (
        <TimeGrid
          value={`${two(value.hour)}:${two(value.minute)}`}
          onPick={(time) => {
            const [hour = 9, minute = 0] = time.split(":").map(Number);
            setClock({ hour, minute });
            onChange({ ...value, hour, minute });
          }}
        />
      ) : null}
      {value.kind === "raw" ? (
        <View className="px-3">
          <Field
            label="Cron"
            hint="Minute, hour, day of the month, month and day of the week"
            value={value.cron}
            error={checked && !checked.valid ? checked.error : undefined}
            autoCapitalize="none"
            autoCorrect={false}
            onChangeText={(cron) => onChange({ kind: "raw", cron })}
          />
        </View>
      ) : (
        <Text size="meta" tone="muted" className="px-4">
          {value.kind === "weekdays" && !value.days.length
            ? "Pick at least one day."
            : whenText(cronFromFriendly(value))}
        </Text>
      )}
    </View>
  );
}
