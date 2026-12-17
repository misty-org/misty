import { Clock } from "lucide-react";
import { useState } from "react";
import { MenuItem, Text, notify, type ThreadSnoozeSetting } from "@misty/ui";
import { pickThreadSnooze, threadSnoozeChoices } from "@/features/settings/thread_options";

// Capture fixed dates at menu open, so a choice cannot roll over at midnight
// or change under the pointer as the live thread clock advances.
export function ThreadSnoozeMenu({
  presets,
  disabled,
  onSnooze,
}: {
  presets: readonly ThreadSnoozeSetting[];
  disabled: boolean;
  onSnooze(until: string): void;
}) {
  const [choices] = useState(() => threadSnoozeChoices(presets, new Date()));
  return choices.map((choice) => {
    const unique = choices.filter((item) => item.label === choice.label).length === 1;
    return (
      <MenuItem
        key={choice.id}
        icon={Clock}
        label={choice.label}
        aria-label={unique ? choice.label : choice.label + " " + choice.hint}
        aria-description={choice.hint || undefined}
        count={
          choice.hint ? (
            <Text tone="muted" size="meta">
              {choice.hint}
            </Text>
          ) : undefined
        }
        disabled={disabled}
        onSelect={() => {
          const until = pickThreadSnooze(choice);
          if (!until) {
            notify({
              message: "That time has passed. Choose another snooze option.",
              tone: "error",
            });
            return;
          }
          onSnooze(until);
        }}
      />
    );
  });
}
