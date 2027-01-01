import { Icon, OptionRow, Text } from "@misty-ui/mobile";
import { Plus } from "lucide-react-native";
import { useState } from "react";
import { useTasks } from "@/state/taskStore";
import { LabelForm } from "../LabelForm";
import { ToneMark } from "../ToneMark";

/** The labels of a Space, several of them picked, and a new one when none fits. */
export function LabelChoices({
  spaceId,
  picked,
  onChange,
}: {
  spaceId: string;
  picked: readonly string[];
  onChange: (ids: string[]) => void;
}) {
  const labels = useTasks((state) => state.labels).filter((label) => label.space_id === spaceId);
  const [making, setMaking] = useState(false);
  if (making)
    return (
      <LabelForm
        spaceId={spaceId}
        onDone={(made) => {
          setMaking(false);
          if (made) onChange([...picked, made.id]);
        }}
      />
    );
  return (
    <>
      {labels.length ? null : (
        <Text tone="muted" className="px-4 py-2">
          Labels sort tasks across every team in this Space.
        </Text>
      )}
      {labels.map((label) => {
        const on = picked.includes(label.id);
        return (
          <OptionRow
            key={label.id}
            many
            label={label.name}
            mark={<ToneMark tone={label.tone} />}
            selected={on}
            onPress={() =>
              onChange(on ? picked.filter((id) => id !== label.id) : [...picked, label.id])
            }
          />
        );
      })}
      <OptionRow
        label="New label"
        mark={<Icon icon={Plus} color="cream-muted" />}
        onPress={() => setMaking(true)}
      />
    </>
  );
}
