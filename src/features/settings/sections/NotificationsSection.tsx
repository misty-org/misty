import { DesktopSettingsRow as Row } from "@/features/settings/components/DesktopSettingsUI";
import { useMessageNotices } from "@/shared/lib/message_notices";
import { useTaskNotices, type DueReminder } from "@/shared/lib/task_notices";
import { ChoiceControl, SwitchControl } from "@/features/settings/SettingsControls";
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
  const tasks = useTaskNotices((state) => state.value);
  const changeTasks = (next: Partial<typeof tasks>) =>
    useTaskNotices.getState().set((current) => ({ ...current, ...next }));
  const prefs = useMessageNotices((state) => state.value);
  const change = (next: Partial<typeof prefs>) =>
    useMessageNotices.getState().set((current) => ({ ...current, ...next }));
  return (
    <>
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
      <PreferenceRow id="agents.run_notifications" />
    </>
  );
}
