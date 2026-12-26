import type { BotCardSpec } from "@misty/work/bots/bot_card_types";
import { cardFolders, cardTeams, formatDollarsCents, formatWorkingTime } from "@misty/work/bots/bot_card_words";
import type { SpaceTeam } from "@misty/work/tasks/task_types";

/** What a Bot's card says, in the words the card on a computer uses. */
export const cardDisplay = (card: BotCardSpec, teams: readonly SpaceTeam[]) => ({
  jobSummary: card.job.trim() || "Describe what this Bot does.",
  permissionMode: card.permission_mode,
  siteScope: card.open_web_enabled && !card.sites.length ? ("open_web" as const) : ("my_sites" as const),
  listedSites: card.sites.map((site) => site.label || site.origin),
  folders: cardFolders(card.allowed_projects),
  teams: cardTeams(card.allowed_projects).map((id) => teams.find((team) => team.id === id)?.name ?? id),
  dailyLimit: { workingTime: formatWorkingTime(card.daily_minutes_limit), dollars: formatDollarsCents(card.daily_usd_limit_cents) },
});

export const bypassWarning = "Bypass runs local commands without asking while internet access is on. Untrusted pages could influence what it runs.";
