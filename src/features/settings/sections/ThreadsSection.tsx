// T3's thread options, adapted to Misty's reader-local organizer.
import { ThreadInactivityDays, ThreadSnoozeOptions } from "@misty/ui";
import { DesktopSettingsRow as SettingsRow } from "@/features/settings/components/DesktopSettingsUI";
import { SwitchControl } from "@/features/settings/SettingsControls";
import { defaultSnoozes, readThreadOptions } from "@/features/settings/thread_options";
import type { SettingsContentProps } from "@/features/settings/settings_types";
export function ThreadsSection({
  working,
  document,
  onSettingChange,
}: Pick<SettingsContentProps, "working" | "document" | "onSettingChange">) {
  const { workingShelf, groupSections, autoSettle, days, limitSnooze, presets } = readThreadOptions(
    document.threads,
  );
  return (
    <>
      <SettingsRow
        label="Working section"
        description="Fold running threads into Working on this device. Requests for input or approval return to Active immediately. Pinned and grouped threads stay in place."
      >
        <SwitchControl
          checked={workingShelf}
          disabled={working}
          onChange={(value) => onSettingChange("threads", "working_shelf", value)}
        />
      </SettingsRow>
      <SettingsRow
        label="Thread groups"
        description="Show collapsible groups in Agent threads on this device. Pin one member to keep its active group together in Pinned."
      >
        <SwitchControl
          checked={groupSections}
          disabled={working}
          onChange={(value) => onSettingChange("threads", "group_sections", value)}
        />
      </SettingsRow>
      <SettingsRow
        label="Auto-settle inactive threads"
        description="Group idle threads under Settled on this device. New activity brings them back. Pinned, unread, running and queued threads stay in place."
      >
        <SwitchControl
          checked={autoSettle}
          disabled={working}
          onChange={(value) => onSettingChange("threads", "auto_settle", value)}
        />
      </SettingsRow>
      <SettingsRow
        label="Days before auto-settle"
        description="Choose 1 to 90 days of inactivity."
        indent
        muted={!autoSettle}
      >
        <ThreadInactivityDays
          value={days}
          disabled={working || !autoSettle}
          onChange={(value) => onSettingChange("threads", "days", value)}
        />
      </SettingsRow>
      <SettingsRow
        label="Snooze until limits reset"
        description="Show limited threads under Snoozed on this device until their reset time. Agents stay stopped until you resume them."
      >
        <SwitchControl
          checked={limitSnooze}
          disabled={working}
          onChange={(value) => onSettingChange("threads", "limit_snooze", value)}
        />
      </SettingsRow>
      <SettingsRow
        label="Snooze options"
        description="Set up to eight snooze choices in local time. Indefinite snooze is always available."
        stacked
      >
        <ThreadSnoozeOptions
          disabled={working}
          value={presets}
          defaults={defaultSnoozes}
          onChange={(value) => onSettingChange("threads", "presets", JSON.stringify(value))}
        />
      </SettingsRow>
    </>
  );
}
