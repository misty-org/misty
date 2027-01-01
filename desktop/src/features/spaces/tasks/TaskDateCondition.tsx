import { ArrowLeft } from "lucide-react";
import { useState } from "react";
import { Button, ChoiceGroup, MonthGrid, dayString } from "@misty-ui/desktop";
import { conditionFrom, conditionKinds } from "@misty/core/tasks/taskFilters";
import type { DateCondition as Condition } from "@misty/core/tasks/taskView";

/** The days a list is narrowed to. Each pick shows in the list at once. */
export function DateCondition({
  value,
  onChange,
  onBack,
}: {
  value?: Condition;
  onChange(value: Condition | undefined): void;
  onBack(): void;
}) {
  const today = dayString(new Date());
  const [kind, setKind] = useState<Condition["kind"]>(value?.kind ?? "on");
  const first = value ? (value.kind === "between" ? value.from : value.day) : undefined;
  const second = value?.kind === "between" ? value.to : first;
  const [month, setMonth] = useState(first ?? today);
  const [lastMonth, setLastMonth] = useState(second ?? today);
  return (
    <div className="flex flex-col gap-2 p-2">
      <ChoiceGroup
        label="Which days"
        fill
        value={kind}
        options={conditionKinds}
        onChange={(next) => {
          setKind(next);
          if (first) onChange(conditionFrom(next, first, second ?? first));
        }}
      />
      <MonthGrid
        label={kind === "between" ? "From" : "Day"}
        month={month}
        onMonthChange={setMonth}
        value={first}
        onPick={(day) => onChange(conditionFrom(kind, day, second ?? day))}
      />
      {kind === "between" ? (
        <MonthGrid
          label="To"
          month={lastMonth}
          onMonthChange={setLastMonth}
          value={second}
          min={first}
          onPick={(day) => onChange(conditionFrom(kind, first ?? day, day))}
        />
      ) : null}
      <div className="flex justify-between">
        <Button variant="quiet" size="sm" icon={ArrowLeft} onClick={onBack}>
          Back
        </Button>
        {value ? (
          <Button variant="quiet" size="sm" onClick={() => onChange(undefined)}>
            Clear
          </Button>
        ) : null}
      </div>
    </div>
  );
}
