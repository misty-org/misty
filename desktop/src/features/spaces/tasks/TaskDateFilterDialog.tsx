import { useState } from "react";
import {
  Button,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  MonthGrid,
  dayLabel,
  dayString,
} from "@misty/ui";
import type { DateCondition } from "@misty/work/tasks/task_view";

export function conditionWords(condition: DateCondition) {
  switch (condition.kind) {
    case "on":
      return `On ${dayLabel(condition.day)}`;
    case "before":
      return `Before ${dayLabel(condition.day)}`;
    case "after":
      return `After ${dayLabel(condition.day)}`;
    case "between":
      return `${dayLabel(condition.from)} – ${dayLabel(condition.to)}`;
  }
}

export function DateConditionDialog({
  title,
  start,
  onApply,
  onClose,
}: {
  title: string;
  start?: DateCondition;
  onApply(condition: DateCondition): void;
  onClose(): void;
}) {
  const today = dayString(new Date());
  const [kind, setKind] = useState<DateCondition["kind"]>(start?.kind ?? "on");
  const [first, setFirst] = useState(
    start ? (start.kind === "between" ? start.from : start.day) : today,
  );
  const [second, setSecond] = useState(start?.kind === "between" ? start.to : today);
  const [month, setMonth] = useState(first);
  const [month2, setMonth2] = useState(second);
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : onClose())}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3">
          <ChoiceGroup
            label="How"
            fill
            value={kind}
            onChange={setKind}
            options={[
              { value: "on", label: "On" },
              { value: "before", label: "Before" },
              { value: "after", label: "After" },
              { value: "between", label: "Between" },
            ]}
          />
          <div className="grid grid-cols-2 gap-3">
            <MonthGrid
              label={kind === "between" ? "From" : "Day"}
              month={month}
              onMonthChange={setMonth}
              value={first}
              onPick={setFirst}
            />
            {kind === "between" ? (
              <MonthGrid
                label="To"
                month={month2}
                onMonthChange={setMonth2}
                value={second}
                min={first}
                onPick={setSecond}
              />
            ) : null}
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            onClick={() => {
              onApply(
                kind === "between"
                  ? { kind, from: first, to: second < first ? first : second }
                  : { kind, day: first },
              );
              onClose();
            }}
          >
            Apply
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
