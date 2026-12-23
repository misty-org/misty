import { useState } from "react";
import { notify } from "@misty/ui";
import type { BotRecord } from "@/features/sessions";
import { NEW_SCHEDULE_CRON } from "@misty/work/bots/schedules";
import { errorText } from "@/shared/lib/format";
import { useBotControllerStore } from "./bot_controller";

export type BotScheduleForm = ReturnType<typeof useBotScheduleForm>;

/** A new schedule being written; it outlives the panel it is written in. */
export function useBotScheduleForm(bot: BotRecord | undefined) {
  const [addingSchedule, setAddingSchedule] = useState(false);
  const [scheduleName, setScheduleName] = useState("");
  const [scheduleCron, setScheduleCron] = useState(NEW_SCHEDULE_CRON);
  const [schedulePrompt, setSchedulePrompt] = useState("");

  async function save() {
    if (!bot) return;
    if (!scheduleName.trim() || !schedulePrompt.trim() || !scheduleCron.trim()) {
      notify({ tone: "error", message: "Enter a name, cron schedule, and prompt." });
      return;
    }
    try {
      await useBotControllerStore.getState().saveSchedule(bot, {
        name: scheduleName,
        prompt: schedulePrompt,
        cron: scheduleCron,
        timezone: Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC",
        retryLimit: 1,
        missedRunPolicy: "run_once",
        enabled: true,
      });
    } catch (err) {
      notify({ tone: "error", message: errorText(err) });
      return;
    }
    setScheduleName("");
    setSchedulePrompt("");
    setScheduleCron(NEW_SCHEDULE_CRON);
    setAddingSchedule(false);
  }

  return {
    addingSchedule,
    setAddingSchedule,
    scheduleName,
    setScheduleName,
    scheduleCron,
    setScheduleCron,
    schedulePrompt,
    setSchedulePrompt,
    save,
  };
}
