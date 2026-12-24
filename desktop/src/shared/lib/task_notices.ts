import { dueReminderChoices, type DueReminder } from "@misty/work/notices/phone_notices";
import { createDeviceSetting } from "@/shared/lib/device_setting";

export type { DueReminder };

export interface TaskNoticePrefs {
  assigned: boolean;
  due: DueReminder;
}

const reminders = dueReminderChoices.map(({ value }) => value);

export const useTaskNotices = createDeviceSetting<TaskNoticePrefs>({
  scope: "task-notices",
  defaults: { assigned: true, due: "day_before" },
  normalize: (stored) => {
    const value = (stored && typeof stored === "object" ? stored : {}) as Partial<TaskNoticePrefs>;
    return {
      assigned: value.assigned !== false,
      due: reminders.includes(value.due as DueReminder) ? (value.due as DueReminder) : "day_before",
    };
  },
});

export function dueReminderDays(due: DueReminder): number {
  return due === "off" ? -1 : due === "day" ? 0 : due === "day_before" ? 1 : 3;
}
