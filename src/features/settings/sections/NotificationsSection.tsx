import { useEffect, useState } from "react";
import { Button, notify, useTouch } from "@misty/ui";
import {
  DesktopSettingsRow as Row,
  DesktopSettingsSection,
} from "@/features/settings/components/DesktopSettingsUI";
import { ChoiceControl, SwitchControl } from "@/features/settings/SettingsControls";
import { useDoNotDisturb } from "@/shared/lib/do_not_disturb";
import { useMessageNotices } from "@/shared/lib/message_notices";
import {
  getPushCapability,
  requestPushPermission,
  type PushCapability,
} from "@/features/settings/mobile_push";
import { useTaskNotices, type DueReminder } from "@/shared/lib/task_notices";
import { PreferenceRow } from "./PreferenceRow";

const spaceChoices = [
  { value: "mentions", label: "Mentions" },
  { value: "all", label: "All" },
  { value: "off", label: "Off" },
];

const dueChoices = [
  { value: "off", label: "Off" },
  { value: "day", label: "On the day" },
  { value: "day_before", label: "A day before" },
  { value: "three_days", label: "Three days before" },
];

export function NotificationsSection() {
  const touch = useTouch();
  const [pushCap, setPushCap] = useState<PushCapability>("not-asked");
  const [askingPush, setAskingPush] = useState(false);
  useEffect(() => {
    if (!touch) return;
    void getPushCapability()
      .then(setPushCap)
      .catch(() => undefined);
  }, [touch]);
  const tasks = useTaskNotices((state) => state.value);
  const changeTasks = (next: Partial<typeof tasks>) =>
    useTaskNotices.getState().set((current) => ({ ...current, ...next }));
  const prefs = useMessageNotices((state) => state.value);
  const change = (next: Partial<typeof prefs>) =>
    useMessageNotices.getState().set((current) => ({ ...current, ...next }));
  const dnd = useDoNotDisturb((state) => state.value);

  const pushDescription =
    pushCap === "ready"
      ? "Push notifications are enabled and synced with your mute filters."
      : pushCap === "denied"
        ? "Notifications are disabled in system settings for Misty."
        : pushCap === "needs-distributor"
          ? "Install a UnifiedPush distributor (such as ntfy) to receive push alerts."
          : "Allow push notifications so mentions and agent approvals reach this device.";

  return (
    <>
      {touch ? (
        <DesktopSettingsSection title="Push delivery" section="notifications-push">
          <Row label="Mobile push alerts" description={pushDescription}>
            {pushCap === "ready" ? (
              <Button variant="secondary" disabled>
                Enabled
              </Button>
            ) : (
              <Button
                variant="primary"
                disabled={askingPush}
                onClick={() => {
                  setAskingPush(true);
                  void requestPushPermission()
                    .then((next) => {
                      setPushCap(next);
                      notify({
                        message:
                          next === "ready"
                            ? "Push notifications enabled"
                            : "Notification permission was not granted",
                      });
                    })
                    .finally(() => setAskingPush(false));
                }}
              >
                Enable
              </Button>
            )}
          </Row>
        </DesktopSettingsSection>
      ) : null}
      <DesktopSettingsSection title="Focus" section="notifications-focus">
        <Row
          label="Do not disturb"
          description={
            touch
              ? "Silence message, task, and agent notifications on this device."
              : "Silence message, task, and agent notifications on this computer."
          }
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
            options={spaceChoices}
            disabled={false}
            onValueChange={(spaces) => change({ spaces: spaces as typeof prefs.spaces })}
          />
        </Row>
        <Row label="Message sound">
          <SwitchControl
            checked={prefs.sound}
            disabled={false}
            onChange={(sound) => change({ sound })}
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
            options={dueChoices}
            disabled={false}
            onValueChange={(due) => changeTasks({ due: due as DueReminder })}
          />
        </Row>
      </DesktopSettingsSection>
      <DesktopSettingsSection title="Agent alerts" section="notifications-agents">
        <PreferenceRow id="agents.run_notifications" />
        <PreferenceRow id="agents.run_sounds" />
      </DesktopSettingsSection>
    </>
  );
}
