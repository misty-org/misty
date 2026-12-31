import type { ReactNode } from "react";
import { TimeField } from "@misty-ui/desktop";
import { spaceNoticeChoices } from "@misty/work/spaces/messageNotices";
import {
  DesktopSettingsRow as Row,
  DesktopSettingsSection,
} from "@/features/settings/components/DesktopSettingsUI";
import { ChoiceControl, SwitchControl } from "@/features/settings/SettingsControls";
import { useDoNotDisturb } from "@/shared/lib/doNotDisturb";
import {
  setGlobalNoticePrefs,
  setQuietHours,
  useMessageNotices,
} from "@/shared/lib/messageNotices";
import { dueReminderChoices } from "@misty/work/notices/phoneNotices";
import { useTaskNotices, type DueReminder } from "@/shared/lib/taskNotices";
import { PreferenceRow } from "./PreferenceRow";
import { SoundPreviews } from "./SoundPreviews";

export function NotificationsSection({ alertKinds }: { alertKinds?: ReactNode }) {
  const tasks = useTaskNotices((state) => state.value);
  const changeTasks = (next: Partial<typeof tasks>) =>
    useTaskNotices.getState().set((current) => ({ ...current, ...next }));
  const prefs = useMessageNotices((state) => state.value);
  const quietHours = prefs.quietHours ?? { enabled: false, start: "22:00", end: "08:00", tz: "" };
  const change = (next: Partial<typeof prefs>) => setGlobalNoticePrefs(next);
  const dnd = useDoNotDisturb((state) => state.value);

  return (
    <>
      <DesktopSettingsSection title="Focus" section="notifications-focus">
        <Row
          label="Do not disturb"
          description="Silence message, task, and agent notifications on this device."
        >
          <SwitchControl
            checked={dnd}
            disabled={false}
            onChange={(next) => useDoNotDisturb.getState().set(next)}
          />
        </Row>
        <Row
          label="Quiet hours"
          description="Pause Space notifications automatically between these hours."
        >
          <SwitchControl
            checked={quietHours.enabled}
            disabled={false}
            onChange={(enabled) => setQuietHours({ enabled })}
          />
        </Row>
        {quietHours.enabled ? (
          <Row label="Quiet window">
            <div className="flex items-center gap-2">
              <TimeField
                label="Quiet hours start"
                value={quietHours.start}
                onChange={(start) => setQuietHours({ start })}
              />
              <TimeField
                label="Quiet hours end"
                value={quietHours.end}
                near={quietHours.start}
                onChange={(end) => setQuietHours({ end })}
              />
            </div>
          </Row>
        ) : null}
      </DesktopSettingsSection>
      <DesktopSettingsSection title="Messages" section="notifications-messages">
        <Row label="Space messages">
          <ChoiceControl
            value={prefs.spaces}
            options={spaceNoticeChoices}
            disabled={false}
            onValueChange={(spaces) => change({ spaces: spaces as typeof prefs.spaces })}
          />
        </Row>
        <Row label="Count on the app icon">
          <SwitchControl
            checked={prefs.badge}
            disabled={false}
            onChange={(badge) => change({ badge })}
          />
        </Row>
      </DesktopSettingsSection>
      <DesktopSettingsSection title="Tasks" section="notifications-tasks">
        <Row label="Tasks given to you">
          <SwitchControl
            checked={tasks.assigned}
            disabled={false}
            onChange={(assigned) => changeTasks({ assigned })}
          />
        </Row>
        <Row label="Due date reminders">
          <ChoiceControl
            value={tasks.due}
            options={dueReminderChoices}
            disabled={false}
            onValueChange={(due) => changeTasks({ due: due as DueReminder })}
          />
        </Row>
      </DesktopSettingsSection>
      <DesktopSettingsSection title="Agent alerts" section="notifications-agents">
        <PreferenceRow id="agents.run_notifications" />
        <PreferenceRow id="agents.run_sounds" />
      </DesktopSettingsSection>
      {alertKinds}
      <SoundPreviews />
    </>
  );
}
