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
} from "@misty/ui";
import type { TaskRecurrence } from "./task_types";

const weekdayNames = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const units: Record<TaskRecurrence["frequency"], [string, string]> = {
  daily: ["day", "days"],
  weekly: ["week", "weeks"],
  monthly: ["month", "months"],
  yearly: ["year", "years"],
};

export function recurrenceWords(rule: TaskRecurrence | undefined | null) {
  if (!rule) return "Doesn't repeat";
  const [one, many] = units[rule.frequency];
  const every =
    rule.interval === 1
      ? { daily: "Every day", weekly: "Every week", monthly: "Every month", yearly: "Every year" }[
          rule.frequency
        ]
      : `Every ${rule.interval} ${rule.interval === 1 ? one : many}`;
  if (rule.frequency === "weekly" && rule.weekdays?.length)
    return `${every} on ${rule.weekdays.map((day) => weekdayNames[day]).join(", ")}`;
  return every;
}

function zone() {
  try {
    return Intl.DateTimeFormat().resolvedOptions().timeZone;
  } catch {
    return undefined;
  }
}

function RepeatDialog({
  start,
  onSave,
  onClose,
}: {
  start: TaskRecurrence | null | undefined;
  onSave(rule: TaskRecurrence): void;
  onClose(): void;
}) {
  const [frequency, setFrequency] = useState<TaskRecurrence["frequency"]>(
    start?.frequency ?? "weekly",
  );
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
                onValueChange={(value) => setFrequency(value as TaskRecurrence["frequency"])}
                options={(Object.keys(units) as TaskRecurrence["frequency"][]).map((value) => ({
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
              onSave({
                frequency,
                interval: count,
                ...(frequency === "weekly" && weekdays.length ? { weekdays } : {}),
                time_zone: zone(),
              });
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
  const simple = (frequency: TaskRecurrence["frequency"]): TaskRecurrence => ({
    frequency,
    interval: 1,
    time_zone: zone(),
  });
  return (
    <>
      <SearchablePicker
        label="Repeat"
        icon={Repeat}
        value={
          value
            ? value.interval === 1 && !value.weekdays?.length
              ? value.frequency
              : "custom"
            : "none"
        }
        options={[
          { value: "none", label: "Doesn't repeat" },
          { value: "daily", label: "Every day" },
          { value: "weekly", label: "Every week" },
          { value: "monthly", label: "Every month" },
          { value: "yearly", label: "Every year" },
          {
            value: "custom",
            label:
              value && (value.interval > 1 || value.weekdays?.length)
                ? recurrenceWords(value)
                : "Custom…",
          },
        ]}
        searchLabel="Repeat…"
        emptyLabel="Nothing matches"
        onPick={(picked) => {
          if (picked === "none") onChange(null);
          else if (picked === "custom") setCustom(true);
          else onChange(simple(picked as TaskRecurrence["frequency"]));
        }}
        trigger={trigger}
      />
      {custom ? (
        <RepeatDialog start={value} onSave={onChange} onClose={() => setCustom(false)} />
      ) : null}
    </>
  );
}
