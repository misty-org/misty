import type { BotCardSpec } from "@misty/work/bots/bot_card_types";
import { formatDollarsCents, formatWorkingTime } from "@misty/work/bots/bot_card_words";

/** What a Bot's card says, in the words the card on a computer uses. */
export const cardDisplay = (card: BotCardSpec) => ({
  jobSummary: card.job.trim() || "Describe what this Bot does.",
  permissionMode: card.permission_mode,
  siteScope: card.open_web_enabled && !card.sites.length ? ("open_web" as const) : ("my_sites" as const),
  listedSites: card.sites.map((site) => site.label || site.origin),
  projects: card.allowed_projects,
  dailyLimit: { workingTime: formatWorkingTime(card.daily_minutes_limit), dollars: formatDollarsCents(card.daily_usd_limit_cents) },
});

export const bypassWarning = "Bypass runs local commands without asking while internet access is on. Untrusted pages could influence what it runs.";
