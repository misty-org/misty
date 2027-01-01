import {
  Button,
  OptionSelect,
  SearchablePicker,
  SettingsRow,
  SettingsSection,
  Switch,
} from "@misty-ui/desktop";
import { estimateScales } from "@misty/core/tasks/estimates";
import type { EstimateScale, TeamSetup } from "@misty/core/tasks/taskTypes";
import type { tasksAPI } from "./tasksApi";

const off = "off";
const cycleLengths = [
  { value: "0", label: "Off" },
  ...Array.from({ length: 8 }, (_, index) => ({
    value: String(index + 1),
    label: index ? `${index + 1} weeks` : "1 week",
  })),
];
const monthsUntil = [
  { value: "0", label: "Never" },
  ...[1, 2, 3, 6, 9, 12].map((months) => ({
    value: String(months),
    label: months === 1 ? "After 1 month" : `After ${months} months`,
  })),
];
const ownZone = Intl.DateTimeFormat().resolvedOptions().timeZone;
const zoneName = (zone: string) => zone.replaceAll("_", " ");
const zones = [...new Set([ownZone, "UTC", ...Intl.supportedValuesOf("timeZone")])].map((zone) => ({
  value: zone,
  label: zoneName(zone),
}));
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
  const zone = setup?.time_zone || ownZone;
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
      {setup?.triage ? (
        <SettingsRow
          label="Require a priority"
          description="A task needs a priority before it can be accepted."
        >
          <Switch
            aria-label="Require a priority"
            disabled={!manage}
            checked={setup.triage_priority ?? false}
            onCheckedChange={(triage_priority) => change({ triage_priority })}
          />
        </SettingsRow>
      ) : null}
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
              time_zone: zone,
            })
          }
        />
      </SettingsRow>
      {cycles ? (
        <>
          <SettingsRow label="Cycles start on">
            <OptionSelect
              aria-label="Cycles start on"
              disabled={!manage}
              value={String(setup?.cycle_weekday ?? 1)}
              options={weekdays}
              onValueChange={(day) => change({ cycle_weekday: Number(day) })}
            />
          </SettingsRow>
          <SettingsRow label="Time zone" description="When a cycle's first day begins.">
            <SearchablePicker
              label="Time zone"
              value={zone}
              options={zones}
              searchLabel="Search time zones…"
              emptyLabel="No time zones match"
              onPick={(time_zone) => change({ time_zone })}
              trigger={
                <Button variant="secondary" disabled={!manage}>
                  {zoneName(zone)}
                </Button>
              }
            />
          </SettingsRow>
          <SettingsRow
            label="Add started tasks"
            description="A task started outside a cycle joins the current one."
          >
            <Switch
              aria-label="Add started tasks"
              disabled={!manage}
              checked={setup?.cycle_started ?? true}
              onCheckedChange={(cycle_started) => change({ cycle_started })}
            />
          </SettingsRow>
          <SettingsRow
            label="Add finished tasks"
            description="A task finished outside a cycle joins the current one."
          >
            <Switch
              aria-label="Add finished tasks"
              disabled={!manage}
              checked={setup?.cycle_done ?? true}
              onCheckedChange={(cycle_done) => change({ cycle_done })}
            />
          </SettingsRow>
        </>
      ) : null}
      <SettingsRow
        label="Finish with the last subtask"
        description="A task is done once its last subtask is."
      >
        <Switch
          aria-label="Finish with the last subtask"
          disabled={!manage}
          checked={setup?.close_parents ?? false}
          onCheckedChange={(close_parents) => change({ close_parents })}
        />
      </SettingsRow>
      <SettingsRow
        label="Finish subtasks with their task"
        description="Subtasks that are still open are done with it."
      >
        <Switch
          aria-label="Finish subtasks with their task"
          disabled={!manage}
          checked={setup?.close_subtasks ?? false}
          onCheckedChange={(close_subtasks) => change({ close_subtasks })}
        />
      </SettingsRow>
      <SettingsRow
        label="Cancel stale tasks"
        description="Open tasks nobody has touched. Those in a cycle or due later stay."
      >
        <OptionSelect
          aria-label="Cancel stale tasks"
          disabled={!manage}
          value={String(setup?.close_after_months ?? 0)}
          options={monthsUntil}
          onValueChange={(months) => change({ close_after_months: Number(months) })}
        />
      </SettingsRow>
      <SettingsRow
        label="Archive finished tasks"
        description="Done and canceled tasks. They can be restored."
      >
        <OptionSelect
          aria-label="Archive finished tasks"
          disabled={!manage}
          value={String(setup?.archive_after_months ?? 0)}
          options={monthsUntil}
          onValueChange={(months) => change({ archive_after_months: Number(months) })}
        />
      </SettingsRow>
    </SettingsSection>
  );
}
