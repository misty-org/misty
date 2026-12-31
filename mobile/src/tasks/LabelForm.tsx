import { tagToneName, tagToneNumbers } from "@misty-ui/shared/tasks";
import { shortNameLimit, type TaskLabel } from "@misty/work/tasks/taskTypes";
import { Button, ButtonPair, ChoiceTile, Field, Notice } from "@misty-ui/mobile";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { tasksApi, useTasks } from "@/model/taskStore";
import { ToneMark } from "./ToneMark";

/** Makes a label, or changes the name and color of one. `onDone` is given it, or nothing when the person changed their mind. */
export function LabelForm({
  spaceId,
  label,
  onDone,
}: {
  spaceId: string;
  label?: TaskLabel;
  onDone: (label?: TaskLabel) => void;
}) {
  const [name, setName] = useState(label?.name ?? "");
  const [tone, setTone] = useState(label?.tone ?? 4);
  const { doing, problem, run } = useDoing();
  const typed = name.trim();
  const save = () =>
    void run("save", async () => {
      const saved = label
        ? await tasksApi.updateLabel(spaceId, label.id, { name: typed, tone })
        : await tasksApi.createLabel(spaceId, typed, tone);
      useTasks.setState(({ labels }) => ({
        labels: label
          ? labels.map((item) => (item.id === saved.id ? saved : item))
          : [...labels, saved],
      }));
      onDone(saved);
    });
  return (
    <View className="gap-3 px-3 pt-1">
      <Field
        autoFocus={!label}
        label="Name"
        value={name}
        onChangeText={setName}
        maxLength={shortNameLimit}
        returnKeyType="done"
      />
      <View
        accessibilityRole="radiogroup"
        accessibilityLabel="Color"
        className="flex-row flex-wrap"
      >
        {tagToneNumbers.map((value) => (
          <ChoiceTile
            key={value}
            label={tagToneName(value)}
            selected={value === tone}
            onPress={() => setTone(value)}
          >
            <ToneMark tone={value} />
          </ChoiceTile>
        ))}
      </View>
      {problem ? <Notice tone="error" message={problem} /> : null}
      <ButtonPair>
        <Button
          size="lg"
          variant="quiet"
          label="Cancel"
          disabled={Boolean(doing)}
          onPress={() => onDone()}
        />
        <Button
          size="lg"
          variant="primary"
          label={label ? "Save" : "Make label"}
          busy={Boolean(doing)}
          disabled={!typed || (typed === label?.name && tone === label.tone)}
          onPress={save}
        />
      </ButtonPair>
    </View>
  );
}
