import { createDeviceSetting } from "@/shared/lib/device_setting";

export type DueReminder = "off" | "day" | "day_before" | "three_days";

export interface TaskNoticePrefs {
  assigned: boolean;
  status: boolean;
  comments: boolean;
  mentions: boolean;
  due: DueReminder;
}

const reminders: DueReminder[] = ["off", "day", "day_before", "three_days"];

export const useTaskNotices = createDeviceSetting<TaskNoticePrefs>({
  scope: "task-notices",
  defaults: { assigned: true, status: true, comments: true, mentions: true, due: "day_before" },
  normalize: (stored) => {
    const value = (stored && typeof stored === "object" ? stored : {}) as Partial<TaskNoticePrefs>;
    return {
      assigned: value.assigned !== false,
      status: value.status !== false,
      comments: value.comments !== false,
      mentions: value.mentions !== false,
      due: reminders.includes(value.due as DueReminder) ? (value.due as DueReminder) : "day_before",
    };
  },
});

export function dueReminderDays(due: DueReminder): number {
  return due === "off" ? -1 : due === "day" ? 0 : due === "day_before" ? 1 : 3;
}
