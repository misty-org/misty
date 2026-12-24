import type { ServerRequest } from "../conversation/conversations_api";
import { createBotAutomationsApi } from "./bot_automations_api";
import type { BotAutomationRecord } from "./bot_automation_types";
import type { BotRecord } from "./bot_identity";
import type { BotScheduleInput, BotScheduleRecord } from "./bot_records";

export const NEW_SCHEDULE_CRON = "0 9 * * *";

/** How a new schedule runs. */
export const newScheduleRules = () =>
  ({
    timezone: Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC",
    retryLimit: 1,
    missedRunPolicy: "run_once",
    enabled: true,
  }) as const;

const parseTime = (iso?: string | null): number | undefined => {
  if (!iso) return undefined;
  const ms = Date.parse(iso);
  return Number.isNaN(ms) ? undefined : ms;
};

/** Converts a server-backed BotAutomationRecord into a UI schedule summary record. */
export function scheduleFromAutomation(row: BotAutomationRecord): BotScheduleRecord {
  return {
    id: row.id,
    botId: row.bot_id,
    botHostDeviceId: row.device_id,
    name: row.name,
    prompt: row.prompt,
    cron: row.cron_expr,
    timezone: row.timezone,
    retryLimit: 1,
    missedRunPolicy: "run_once",
    enabled: row.enabled,
    lastRunAt: parseTime(row.last_run_at),
    lastError: row.consecutive_failures > 0 ? row.last_result || undefined : undefined,
    createdAt: parseTime(row.created_at) ?? Date.now(),
    updatedAt: parseTime(row.updated_at) ?? Date.now(),
  };
}

/** Saves a Bot's schedule directly on the server (replaces legacy per-computer schedules). */
export async function saveBotSchedule(
  request: ServerRequest,
  bot: BotRecord,
  input: BotScheduleInput & { deviceId?: string },
): Promise<BotScheduleRecord> {
  const deviceId = (input.deviceId ?? bot.deviceId ?? "").trim();
  if (!deviceId) {
    throw new Error("Choose a computer for this schedule before saving it.");
  }
  const api = createBotAutomationsApi(request);
  const saved = await api.save({
    id: input.id,
    bot_id: bot.botId,
    device_id: deviceId,
    name: input.name.trim(),
    prompt: input.prompt.trim(),
    cron_expr: input.cron.trim(),
    timezone: input.timezone,
    enabled: input.enabled,
  });
  return scheduleFromAutomation(saved);
}

/** Loads all active server-backed schedules for a Bot. */
export async function listBotSchedules(
  request: ServerRequest,
  botId: string,
): Promise<BotScheduleRecord[]> {
  const api = createBotAutomationsApi(request);
  const rows = await api.list({ botId });
  return rows.map(scheduleFromAutomation);
}

/** Soft-deletes (trashes) all server-backed schedules for a Bot before archiving it. */
export async function endBotSchedules(request: ServerRequest, botId: string): Promise<void> {
  const api = createBotAutomationsApi(request);
  const rows = await api.list({ botId });
  for (const row of rows) {
    await api.trash(row.id);
  }
}
