import { offeredOptions, picks, toggledPick, typedValue } from "@misty/work/tasks/taskFields";
import type { TeamField } from "@misty/work/tasks/taskTypes";
import { Button, Field, OptionRow } from "@misty-ui/mobile";
import { useState } from "react";
import { View } from "react-native";
import { DayChoices } from "./DayChoices";

/** Gives one of a team's own fields a value. `onChange` keeps the sheet open, for a field of several. */
export function FieldChoices({
  field,
  value,
  onPick,
  onChange,
}: {
  field: TeamField;
  value: string;
  onPick: (value: string) => void;
  onChange: (value: string) => void;
}) {
  switch (field.kind) {
    case "date":
      return <DayChoices value={value || undefined} onPick={onPick} />;
    case "checkbox":
      return (
        <>
          <OptionRow label="Yes" selected={value === "true"} onPress={() => onPick("true")} />
          <OptionRow label="No" selected={value !== "true"} onPress={() => onPick("false")} />
        </>
      );
    case "select":
      return offeredOptions(field, value).map((option) => (
        <OptionRow
          key={option}
          label={option}
          selected={option === value}
          onPress={() => onPick(option)}
        />
      ));
    case "multiselect":
      return offeredOptions(field, value).map((option) => (
        <OptionRow
          key={option}
          many
          label={option}
          selected={picks(value).includes(option)}
          onPress={() => {
            const next = toggledPick(field, value, option);
            if (next !== undefined) onChange(next);
          }}
        />
      ));
    default:
      return <Typed field={field} value={value} onPick={onPick} />;
  }
}

function Typed({
  field,
  value,
  onPick,
}: {
  field: TeamField;
  value: string;
  onPick: (value: string) => void;
}) {
  const [typed, setTyped] = useState(value);
  const next = typedValue(field, typed);
  const save = () => {
    if (next !== undefined) onPick(next);
  };
  return (
    <View className="gap-3 px-3 pt-1">
      <Field
        autoFocus
        label={field.name}
        value={typed}
        onChangeText={setTyped}
        keyboardType={field.kind === "number" ? "decimal-pad" : "default"}
        error={
          next !== undefined
            ? undefined
            : typed.trim()
              ? "Enter a number."
              : "This field can’t be empty."
        }
        returnKeyType="done"
        onSubmitEditing={save}
      />
      <Button
        size="lg"
        variant="primary"
        label="Save"
        disabled={next === undefined || next === value}
        onPress={save}
      />
    </View>
  );
}
