import { useMemo, useState } from "react";
import { AutomationTimeEditor, type AutomationScheduleValue } from "@misty/ui";
import {
  cronFromScheduleValue,
  localTimezoneName,
  previewRunsForSchedule,
  scheduleValueFromCron,
} from "../../bots/automation_schedule_adapter";

/** When a workflow runs by itself. */
export function ScheduleField({
  value,
  onChange,
  disabled,
}: {
  value: unknown;
  onChange(value: { cron: string; timezone: string }): void;
  disabled?: boolean;
}) {
  const kept = value as { cron?: string; timezone?: string } | undefined;
  const cron = kept?.cron ?? "0 9 * * 1-5";
  const timezone = kept?.timezone || localTimezoneName();
  // What is being chosen may not be a time yet, such as weekdays with no day picked.
  const [draft, setDraft] = useState<{ cron: string; value: AutomationScheduleValue } | null>(null);
  const shown = draft && draft.cron === cron ? draft.value : scheduleValueFromCron(cron);
  const preview = useMemo(() => previewRunsForSchedule(shown, timezone), [shown, timezone]);
  return (
    <AutomationTimeEditor
      value={shown}
      disabled={disabled}
      timezone={timezone}
      nextRuns={preview.nextRuns}
      error={preview.error}
      onChange={(next) => {
        const made = cronFromScheduleValue(next).cron ?? cron;
        setDraft({ cron: made, value: next });
        if (made !== cron) onChange({ cron: made, timezone });
      }}
    />
  );
}
