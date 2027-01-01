import type { BotCardSpec, BotPermissionMode } from "./botCardTypes";

const MODE_RANK: Record<BotPermissionMode, number> = {
  ask: 0,
  approved_ahead: 1,
  bypass: 2,
};

export function formatWorkingTime(minutes: number): string {
  if (!Number.isFinite(minutes) || minutes <= 0) return "No limit";
  if (minutes < 60) return `${Math.round(minutes)} min`;
  const hours = minutes / 60;
  if (Number.isInteger(hours)) return `${hours} ${hours === 1 ? "hour" : "hours"}`;
  const wholeHours = Math.floor(minutes / 60);
  const remMinutes = Math.round(minutes % 60);
  return remMinutes > 0 ? `${wholeHours}h ${remMinutes}m` : `${wholeHours}h`;
}

export function formatDollarsCents(cents: number | null | undefined): string | undefined {
  if (cents === null || cents === undefined || cents <= 0) return undefined;
  return `$${(cents / 100).toFixed(cents % 100 === 0 ? 0 : 2)}`;
}

/** A card's one signed list holds the folders a Bot may code in, and the ids of the teams it is kept to. */
const isFolder = (entry: string) => /[/\\]/.test(entry) || entry.startsWith("ssh:");
export const cardFolders = (entries: readonly string[]) => entries.filter(isFolder);
export const cardTeams = (entries: readonly string[]) =>
  entries.filter((entry) => !isFolder(entry));

/** How a card names every Space. Older cards have an empty list for it. */
export const everySpace = ["*"];
export const usesEverySpace = (card: Pick<BotCardSpec, "allowed_spaces">) =>
  !card.allowed_spaces.length || card.allowed_spaces.includes("*");

/**
 * What a new Bot has before its owner allows anything: Full access, so it reads public pages and works in the Spaces
 * without asking. A folder, commands, a sign-in and clicking on a website still need a yes and go on its card. The
 * server and the background program start from the same card.
 */
export const startingBotCard: BotCardSpec = {
  job: "",
  provider: "",
  model: "",
  usual_space_id: null,
  allowed_spaces: everySpace,
  allowed_projects: [],
  sites: [],
  open_web_enabled: false,
  command_line_enabled: false,
  allowed_network_hosts: [],
  approved_actions: [],
  permission_mode: "bypass",
  daily_minutes_limit: 60,
  daily_usd_limit_cents: 500,
  default_device_id: null,
  automations_summary: [],
};

/** Zero stands for no limit, which is the most a Bot can be given. */
const minutesAllowed = (card: BotCardSpec) =>
  card.daily_minutes_limit > 0 ? card.daily_minutes_limit : Number.POSITIVE_INFINITY;
const dollarsAllowed = (card: BotCardSpec) =>
  card.daily_usd_limit_cents > 0 ? card.daily_usd_limit_cents : Number.POSITIVE_INFINITY;

/**
 * Whether `next` lets the Bot do more than `before`, which Touch ID confirms. A new Bot is held against the starting
 * card. Its name, job, manner, engine and model are not powers, and neither is anything taken away.
 */
export function isRaisingBotPowers(before: BotCardSpec | null, next: BotCardSpec): boolean {
  if (!before) {
    return isRaisingBotPowers(
      { ...startingBotCard, default_device_id: next.default_device_id },
      next,
    );
  }
  if (next.default_device_id !== before.default_device_id && next.default_device_id) return true;
  if (MODE_RANK[next.permission_mode] > MODE_RANK[before.permission_mode]) return true;
  if (minutesAllowed(next) > minutesAllowed(before)) return true;
  if (dollarsAllowed(next) > dollarsAllowed(before)) return true;
  if (next.open_web_enabled && !before.open_web_enabled) return true;
  if (next.command_line_enabled && !before.command_line_enabled) return true;

  if (!usesEverySpace(before)) {
    const prevSpaces = new Set(before.allowed_spaces);
    if (usesEverySpace(next) || next.allowed_spaces.some((id) => !prevSpaces.has(id)))
      return true;
  }

  const prevProjects = new Set(before.allowed_projects);
  if (next.allowed_projects.some((id) => !prevProjects.has(id))) return true;

  // A card without teams on it leaves a Bot every team of its Space.
  if (cardTeams(before.allowed_projects).length && !cardTeams(next.allowed_projects).length)
    return true;

  const prevHosts = new Set(before.allowed_network_hosts);
  if (next.allowed_network_hosts.some((host) => !prevHosts.has(host))) return true;

  const prevActions = new Set(before.approved_actions);
  if (next.approved_actions.some((action) => !prevActions.has(action))) return true;

  const prevMcpServers = new Set(before.allowed_mcp_servers ?? []);
  if ((next.allowed_mcp_servers ?? []).some((server) => !prevMcpServers.has(server))) return true;

  const prevSites = new Map(before.sites.map((site) => [site.origin.toLowerCase(), site]));
  for (const site of next.sites) {
    const old = prevSites.get(site.origin.toLowerCase());
    if (!old) return true;
    if (site.click_allowed && !old.click_allowed) return true;
  }
  return false;
}

export function isBypassRisky(card: BotCardSpec): boolean {
  const hasInternet =
    card.open_web_enabled || card.sites.length > 0 || card.allowed_network_hosts.length > 0;
  return card.permission_mode === "bypass" && card.command_line_enabled && hasInternet;
}
