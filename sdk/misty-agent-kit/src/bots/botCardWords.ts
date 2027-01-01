import type { BotCardSpec, BotPermissionMode, BotSiteConfig } from "./botCardTypes";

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

export function parseSiteOrigins(raw: string): BotSiteConfig[] {
  const seen = new Set<string>();
  const out: BotSiteConfig[] = [];
  for (const part of raw.split(/[\n,]+/)) {
    const trimmed = part.trim();
    if (!trimmed) continue;
    const normalized = /^https?:\/\//i.test(trimmed) ? trimmed : `https://${trimmed}`;
    try {
      const parsed = new URL(normalized);
      const origin = parsed.origin.toLowerCase();
      if (seen.has(origin)) continue;
      seen.add(origin);
      out.push({ origin, label: parsed.host, mode: "my_sites", click_allowed: false });
    } catch {
      // Ignore malformed origin strings until valid.
    }
  }
  return out;
}

export function parseCsvList(raw: string): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const part of raw.split(/[\n,]+/)) {
    const trimmed = part.trim();
    if (!trimmed || seen.has(trimmed)) continue;
    seen.add(trimmed);
    out.push(trimmed);
  }
  return out;
}

/** A card's one signed list holds the folders a Bot may code in, and the ids of the teams it is kept to. */
const isFolder = (entry: string) => /[/\\]/.test(entry) || entry.startsWith("ssh:");
export const cardFolders = (entries: readonly string[]) => entries.filter(isFolder);
export const cardTeams = (entries: readonly string[]) =>
  entries.filter((entry) => !isFolder(entry));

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
  allowed_spaces: [],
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
  // On, it gives the Bot a screen and apps. Off, its commands run on the owner's computer again.
  if (!!next.own_computer !== !!before.own_computer) return true;

  // A card without Spaces on it reaches every Space the permits allow.
  if (before.allowed_spaces.length) {
    const prevSpaces = new Set(before.allowed_spaces);
    if (!next.allowed_spaces.length || next.allowed_spaces.some((id) => !prevSpaces.has(id)))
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
