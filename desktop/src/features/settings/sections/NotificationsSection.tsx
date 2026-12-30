import type { ReactNode } from "react";
import { spaceNoticeChoices } from "@misty/work/spaces/message_notices";
import {
  DesktopSettingsRow as Row,
  DesktopSettingsSection,
} from "@/features/settings/components/DesktopSettingsUI";
import { ChoiceControl, SwitchControl } from "@/features/settings/SettingsControls";
import { useDoNotDisturb } from "@/shared/lib/do_not_disturb";
import { useMessageNotices } from "@/shared/lib/message_notices";
import { dueReminderChoices } from "@misty/work/notices/phone_notices";
import { useTaskNotices, type DueReminder } from "@/shared/lib/task_notices";
import { PreferenceRow } from "./PreferenceRow";
import { SoundPreviews } from "./SoundPreviews";

export function NotificationsSection({ alertKinds }: { alertKinds?: ReactNode }) {
  const tasks = useTaskNotices((state) => state.value);
  const changeTasks = (next: Partial<typeof tasks>) =>
    useTaskNotices.getState().set((current) => ({ ...current, ...next }));
  const prefs = useMessageNotices((state) => state.value);
  const change = (next: Partial<typeof prefs>) =>
    useMessageNotices.getState().set((current) => ({ ...current, ...next }));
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
