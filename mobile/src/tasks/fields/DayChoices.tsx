import { plainDay } from "@misty/work/tasks/task_dates";
import { dueChoices } from "@misty/work/tasks/task_moves";
import { dayString, Icon, MonthGrid, OptionRow, type DayString } from "@misty/ui-native";
import { CalendarDays } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";

/** A day to pick: one of the near ones, or any from a month. */
export function DayChoices({ value, min, max, onPick }: { value?: DayString; min?: DayString; max?: DayString; onPick: (day: DayString) => void }) {
  const [month, setMonth] = useState<DayString>(value || dayString(new Date()));
  return (
    <>
      {dueChoices()
        .filter(({ day }) => !(min && day < min) && !(max && day > max))
        .map(({ label, day }) => (
          <OptionRow key={label} label={label} detail={plainDay(day)} mark={<Icon icon={CalendarDays} color="cream-muted" />} onPress={() => onPick(day)} />
        ))}
      <View className="pt-2">
        <MonthGrid month={month} onMonthChange={setMonth} value={value || undefined} min={min} max={max} onPick={onPick} />
      </View>
    </>
  );
}
