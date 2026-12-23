import {
  hostBotScheduleDelete,
  hostBotScheduleUpsert,
  hostBotStateGet,
} from "../host/host_requests";
import type { BotRecord } from "./bot_identity";
import { fromDurableSchedule, type BotScheduleInput, type BotScheduleRecord } from "./bot_records";

export const NEW_SCHEDULE_CRON = "0 9 * * *";

/** How a new schedule runs. */
export const newScheduleRules = () =>
  ({
    timezone: Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC",
    retryLimit: 1,
    missedRunPolicy: "run_once",
    enabled: true,
  }) as const;

/** Saves a schedule on the Bot's computer, with what that computer needs to start the Bot. */
export async function saveBotSchedule(
  bot: BotRecord,
  input: BotScheduleInput,
): Promise<BotScheduleRecord> {
  const { schedule } = await hostBotScheduleUpsert(bot.deviceId, {
    id: input.id,
    bot_id: bot.botId,
    name: input.name.trim(),
    prompt: input.prompt.trim(),
    cron: input.cron.trim(),
    timezone: input.timezone,
    retry_limit: input.retryLimit,
    missed_run_policy: input.missedRunPolicy,
    enabled: input.enabled,
    setup: {
      session_id: bot.sessionId,
      provider: bot.provider,
      model: bot.model || undefined,
      location: bot.locationOverride || undefined,
      instructions: bot.instructions || undefined,
    },
  });
  return fromDurableSchedule(schedule, bot.deviceId);
}

/**
 * Tells the computer about a changed Bot, so its schedules start the new one. Schedules `known` from the computer the
 * Bot moved from come along.
 */
export async function refreshBotSchedules(
  bot: BotRecord,
  known: readonly BotScheduleRecord[],
): Promise<BotScheduleRecord[]> {
  const saved = await hostBotStateGet(bot.deviceId, bot.botId);
  const done: BotScheduleRecord[] = [];
  for (const raw of saved.schedules ?? [])
    done.push(await saveBotSchedule(bot, fromDurableSchedule(raw, bot.deviceId)));
  for (const schedule of known) {
    const from = schedule.botHostDeviceId;
    if (!from || from === bot.deviceId) continue;
    // Off the old computer first, so two computers never run the same schedule.
    await hostBotScheduleDelete(from, schedule.id).catch(() => {
      throw new Error(
        `"${schedule.name}" is still scheduled on this Bot's old computer. It moves here once that computer is online.`,
      );
    });
    done.push(await saveBotSchedule(bot, schedule));
  }
  return done;
}

/**
 * Takes a Bot's schedules off its computer before the Bot is deleted, since that computer would go on starting it.
 * While it can't be reached, a Bot it is known to start on its own can't be deleted.
 */
export async function endBotSchedules(
  bot: BotRecord,
  known: readonly BotScheduleRecord[],
): Promise<void> {
  const saved = await hostBotStateGet(bot.deviceId, bot.botId).catch(() => null);
  if (!saved && known.some((schedule) => schedule.enabled))
    throw new Error(
      `${bot.deviceName || "Its computer"} still starts this Bot on a schedule. Delete the Bot once that computer is online.`,
    );
  for (const { id } of saved?.schedules ?? []) await hostBotScheduleDelete(bot.deviceId, id);
}
