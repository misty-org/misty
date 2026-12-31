import { createPort } from "./seams";

export interface BotScheduleInput {
  name: string;
  botId: string;
  cron: string;
  timezone: string;
  prompt: string;
  enabled?: boolean;
}

/** Makes the `Schedule → Bot` workflow on the Automations page, for a feature that can't reach that page. */
export interface BotSchedulePort {
  create(input: BotScheduleInput): Promise<string>;
}

export const botSchedulePort = createPort<BotSchedulePort>("botSchedule");
