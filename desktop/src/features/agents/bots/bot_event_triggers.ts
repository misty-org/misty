import { createDeviceSettingMap } from "@/shared/lib/device_setting_map";

export interface BotAppEventTriggers {
  ownNotification: boolean;
  workDelivered: boolean;
  newTask: boolean;
}

const DEFAULT_TRIGGERS: BotAppEventTriggers = {
  ownNotification: false,
  workDelivered: false,
  newTask: false,
};

const triggerStorage = createDeviceSettingMap<BotAppEventTriggers>({
  scope: "bots.app-event-triggers.v1",
  normalize(raw) {
    if (!raw || typeof raw !== "object") return undefined;
    const item = raw as Partial<BotAppEventTriggers>;
    return {
      ownNotification: item.ownNotification === true,
      workDelivered: item.workDelivered === true,
      newTask: item.newTask === true,
    };
  },
});

export function useBotEventTriggers(botId: string): BotAppEventTriggers {
  return triggerStorage.useEntry(botId) ?? DEFAULT_TRIGGERS;
}

export function setBotEventTriggers(botId: string, patch: Partial<BotAppEventTriggers>) {
  triggerStorage.set(botId, (prev) => ({
    ...(prev ?? DEFAULT_TRIGGERS),
    ...patch,
  }));
}

export function botsSubscribedToAppEvent(
  eventKind: keyof BotAppEventTriggers,
  botIds: readonly string[],
): string[] {
  return botIds.filter((id) => Boolean(triggerStorage.get(id)?.[eventKind]));
}
