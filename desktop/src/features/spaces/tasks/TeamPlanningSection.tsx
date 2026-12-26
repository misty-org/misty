import { OptionSelect, SettingsRow, SettingsSection, Switch } from "@misty/ui";
import { estimateScales } from "@misty/work/tasks/estimates";
import type { EstimateScale, TeamSetup } from "@misty/work/tasks/task_types";
import type { tasksAPI } from "./tasks_api";

const off = "off";
const cycleLengths = [
  { value: "0", label: "Off" },
  ...Array.from({ length: 8 }, (_, index) => ({
    value: String(index + 1),
    label: index ? `${index + 1} weeks` : "1 week",
  })),
];
const dayName = new Intl.DateTimeFormat(undefined, { weekday: "long", timeZone: "UTC" });
/** The days of the week from Sunday, which the 3rd of January 2021 was. */
const weekdays = Array.from({ length: 7 }, (_, day) => ({
  value: String(day),
  label: dayName.format(new Date(Date.UTC(2021, 0, 3 + day))),
}));

/** How a team plans its work: what comes in, how big it is and when it is done. */
export function TeamPlanningSection({
  setup,
  manage,
  onChange,
}: {
  setup: TeamSetup | undefined;
  manage: boolean;
  onChange(change: Parameters<typeof tasksAPI.updateSetup>[2]): Promise<unknown>;
}) {
  const change = (next: Parameters<typeof onChange>[0]) =>
    void onChange(next).catch(() => undefined);
  const cycles = setup?.cycle_weeks ?? 0;
  return (
    <SettingsSection>
      <SettingsRow
        label="Triage"
        description="Tasks that people outside the team make wait there, until someone in it accepts them."
      >
        <Switch
          aria-label="Triage"
          disabled={!manage}
          checked={setup?.triage ?? false}
          onCheckedChange={(triage) => change({ triage })}
        />
      </SettingsRow>
      <SettingsRow label="Estimates" description="How big a task is.">
        <OptionSelect
          aria-label="Estimates"
          disabled={!manage}
          value={setup?.estimates || off}
          options={estimateScales.map(({ value, label }) => ({ value: value || off, label }))}
          onValueChange={(value) =>
            change({ estimates: value === off ? "" : (value as EstimateScale) })
          }
        />
      </SettingsRow>
      <SettingsRow
        label="Cycles"
        description="Stretches of weeks to plan in. What isn't done moves on to the next one."
      >
        <OptionSelect
          aria-label="Cycles"
          disabled={!manage}
          value={String(cycles)}
          options={cycleLengths}
          onValueChange={(weeks) =>
            change({
              cycle_weeks: Number(weeks),
              time_zone: Intl.DateTimeFormat().resolvedOptions().timeZone,
            })
          }
        />
      </SettingsRow>
      {cycles ? (
        <SettingsRow label="Cycles start on">
          <OptionSelect
            aria-label="Cycles start on"
            disabled={!manage}
            value={String(setup?.cycle_weekday ?? 1)}
            options={weekdays}
            onValueChange={(day) => change({ cycle_weekday: Number(day) })}
          />
        </SettingsRow>
      ) : null}
    </SettingsSection>
  );
}
