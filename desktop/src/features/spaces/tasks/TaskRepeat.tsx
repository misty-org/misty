import { Repeat } from "lucide-react";
import { useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  Input,
  OptionSelect,
  SearchablePicker,
  Segment,
  SegmentTrack,
} from "@misty-ui/desktop";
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

function RepeatDialog({
  start,
  onSave,
  onClose,
}: {
  start: TaskRecurrence | null | undefined;
  onSave(rule: TaskRecurrence): void;
  onClose(): void;
}) {
  const [frequency, setFrequency] = useState<Frequency>(start?.frequency ?? "weekly");
  const [interval, setInterval] = useState(String(start?.interval ?? 1));
  const [weekdays, setWeekdays] = useState<number[]>(start?.weekdays ?? []);
  const count = Math.min(99, Math.max(1, Number(interval) || 1));
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : onClose())}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>Repeat</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <div className="grid grid-cols-2 gap-3">
            <Field label="Every">
              <Input
                inputMode="numeric"
                value={interval}
                onChange={(event) => setInterval(event.target.value.replace(/\D/g, "").slice(0, 2))}
              />
            </Field>
            <Field label="Unit">
              <OptionSelect
                value={frequency}
                onValueChange={(value) => setFrequency(value as Frequency)}
                options={everyFrequency.map((value) => ({
                  value,
                  label: units[value][count === 1 ? 0 : 1],
                }))}
              />
            </Field>
          </div>
          {frequency === "weekly" ? (
            <SegmentTrack role="group" aria-label="On these days">
              {weekdayNames.map((name, day) => (
                <Segment
                  key={name}
                  role="checkbox"
                  aria-checked={weekdays.includes(day)}
                  onClick={() =>
                    setWeekdays((previous) =>
                      previous.includes(day)
                        ? previous.filter((item) => item !== day)
                        : [...previous, day].sort(),
                    )
                  }
                >
                  {name}
                </Segment>
              ))}
            </SegmentTrack>
          ) : null}
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            onClick={() => {
              onSave(repeatRule(frequency, count, weekdays));
              onClose();
            }}
          >
            Save
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function TaskRepeatPicker({
  value,
  onChange,
  trigger,
}: {
  value: TaskRecurrence | undefined;
  onChange(rule: TaskRecurrence | null): void;
  trigger: React.ReactElement;
}) {
  const [custom, setCustom] = useState(false);
  return (
    <>
      <SearchablePicker
        label="Repeat"
        icon={Repeat}
        value={repeatChoice(value)}
        options={[
          { value: "none", label: "Doesn't repeat" },
          { value: "daily", label: "Every day" },
          { value: "weekly", label: "Every week" },
          { value: "monthly", label: "Every month" },
          { value: "yearly", label: "Every year" },
          {
            value: "custom",
            label: repeatChoice(value) === "custom" ? recurrenceWords(value) : "Custom…",
          },
        ]}
        searchLabel="Repeat…"
        emptyLabel="Nothing matches"
        onPick={(picked) => {
          if (picked === "none") onChange(null);
          else if (picked === "custom") setCustom(true);
          else onChange(repeatRule(picked as Frequency));
        }}
        trigger={trigger}
      />
      {custom ? (
        <RepeatDialog start={value} onSave={onChange} onClose={() => setCustom(false)} />
      ) : null}
    </>
  );
}
