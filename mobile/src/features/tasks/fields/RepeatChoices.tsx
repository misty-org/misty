import {
  everyFrequency,
  recurrenceWords,
  repeatChoice,
  repeatRule,
  units,
  weekdayNames,
  type Frequency,
} from "@misty/core/tasks/recurrence";
import type { TaskRecurrence } from "@misty/core/tasks/taskTypes";
import { Button, ChoiceGroup, OptionRow, PropertyChip, Stepper, Text } from "@misty-ui/mobile";
import { useState } from "react";
import { View } from "react-native";

/** How often a task comes back: one of the plain rules, or one the person puts together. */
export function RepeatChoices({
  value,
  onPick,
}: {
  value?: TaskRecurrence;
  onPick: (rule: TaskRecurrence | null) => void;
}) {
  const [rule, setRule] = useState<{
    frequency: Frequency;
    interval: number;
    weekdays: number[];
  }>();
  const chosen = repeatChoice(value);
  if (!rule)
    return (
      <>
        <OptionRow
          label={recurrenceWords(undefined)}
          selected={chosen === "none"}
          onPress={() => onPick(null)}
        />
        {everyFrequency.map((frequency) => (
          <OptionRow
            key={frequency}
            label={recurrenceWords(repeatRule(frequency))}
            selected={chosen === frequency}
            onPress={() => onPick(repeatRule(frequency))}
          />
        ))}
        <OptionRow
          label="Custom…"
          line={chosen === "custom" ? recurrenceWords(value) : undefined}
          selected={chosen === "custom"}
          onPress={() =>
            setRule({
              frequency: value?.frequency ?? "weekly",
              interval: value?.interval ?? 1,
              weekdays: value?.weekdays ?? [],
            })
          }
        />
      </>
    );
  const { frequency, interval, weekdays } = rule;
  const next = repeatRule(frequency, interval, weekdays);
  return (
    <View className="gap-3 pt-1">
      <View className="px-4">
        <ChoiceGroup
          label="Repeats by"
          value={frequency}
          options={everyFrequency.map((value) => ({
            value,
            label: units[value][0].replace(/^./, (letter) => letter.toUpperCase()),
          }))}
          onChange={(value) => setRule({ ...rule, frequency: value })}
        />
      </View>
      <Stepper
        label={`Every ${interval === 1 ? units[frequency][0] : `${interval} ${units[frequency][1]}`}`}
        value={interval}
        min={1}
        max={99}
        onChange={(value) => setRule({ ...rule, interval: value })}
      />
      {frequency === "weekly" ? (
        <View className="flex-row flex-wrap gap-1.5 px-4">
          {weekdayNames.map((name, day) => {
            const on = weekdays.includes(day);
            return (
              <PropertyChip
                key={name}
                label="Weekday"
                value={name}
                mark={null}
                selected={on}
                onPress={() =>
                  setRule({
                    ...rule,
                    weekdays: on ? weekdays.filter((each) => each !== day) : [...weekdays, day],
                  })
                }
              />
            );
          })}
        </View>
      ) : null}
      <Text size="meta" tone="muted" className="px-4">
        {recurrenceWords(next)}
      </Text>
      <Button
        size="lg"
        variant="primary"
        label="Repeat like this"
        className="mx-3"
        onPress={() => onPick(next)}
      />
    </View>
  );
}
