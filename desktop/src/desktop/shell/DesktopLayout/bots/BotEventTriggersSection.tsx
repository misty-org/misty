import { Switch, SettingsRow, SettingsSection, notify } from "@misty-ui/desktop";
import {
  botsSubscribedToAppEvent,
  setBotEventTriggers,
  useBotEventTriggers,
  type BotAppEventTriggers,
} from "@/features/agents/botResults";

export {
  botsSubscribedToAppEvent,
  setBotEventTriggers,
  useBotEventTriggers,
  type BotAppEventTriggers,
};

export function BotEventTriggersSection({ botId, botName }: { botId: string; botName: string }) {
  const triggers = useBotEventTriggers(botId);

  const toggle = (key: keyof BotAppEventTriggers, label: string, checked: boolean) => {
    setBotEventTriggers(botId, { [key]: checked });
    notify({
      message: checked
        ? `${botName} will wake on ${label}.`
        : `${botName} will no longer wake on ${label}.`,
    });
  };

  return (
    <SettingsSection title="Wake on app events">
      <SettingsRow
        label="Own notifications"
        description="Wake this Bot when you receive a new notification or mention."
      >
        <Switch
          checked={triggers.ownNotification}
          onCheckedChange={(v) => toggle("ownNotification", "own notifications", v)}
        />
      </SettingsRow>
      <SettingsRow
        label="Delivered work"
        description="Wake this Bot when a coding agent or workflow finishes and delivers results."
      >
        <Switch
          checked={triggers.workDelivered}
          onCheckedChange={(v) => toggle("workDelivered", "delivered work", v)}
        />
      </SettingsRow>
      <SettingsRow
        label="New tasks"
        description="Wake this Bot when a new task is created or assigned to you in Space Tasks."
      >
        <Switch
          checked={triggers.newTask}
          onCheckedChange={(v) => toggle("newTask", "new tasks", v)}
        />
      </SettingsRow>
    </SettingsSection>
  );
}
