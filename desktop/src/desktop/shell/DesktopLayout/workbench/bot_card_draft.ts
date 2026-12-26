import type { BotCardData, BotSignatureStatus } from "@misty/ui";
import type { BotCardSpec, SignedBotRecord } from "@misty/work/bots/bot_card_types";
import {
  cardFolders,
  cardTeams,
  formatDollarsCents,
  formatWorkingTime,
} from "@misty/work/bots/bot_card_words";
import type { SpaceTeam } from "@misty/work/tasks/task_types";
import type { DevicePlatform, TrustedDeviceRecord } from "@misty/work/devices/device_trust_types";

export {
  cardFolders,
  cardTeams,
  formatDollarsCents,
  formatWorkingTime,
  isBypassRisky,
  isRaisingBotPowers,
  parseCsvList,
  parseSiteOrigins,
} from "@misty/work/bots/bot_card_words";

export interface DeviceRowLike {
  id: string;
  name: string;
  platform: string;
  online: boolean;
  remote_control: boolean;
  is_main?: boolean;
  main?: boolean;
  last_seen_at?: string;
}

const teamNames = (card: BotCardSpec, teams: readonly SpaceTeam[] = []) =>
  cardTeams(card.allowed_projects).map((id) => teams.find((team) => team.id === id)?.name ?? id);

export function toBotCardDisplayData(params: {
  name: string;
  botSeed?: string;
  botVariant?: string;
  card: BotCardSpec;
  defaultDeviceName: string;
  usualSpaceName: string;
  teams?: readonly SpaceTeam[];
  cardVersion: number;
  signerDeviceName?: string;
  signedAt?: string | null;
  status?: BotSignatureStatus;
}): BotCardData {
  const { card } = params;
  const hasSites = card.sites.length > 0;
  const siteScope: BotCardData["siteScope"] =
    card.open_web_enabled && !hasSites ? "open_web" : "my_sites";

  return {
    name: params.name.trim() || "New Bot",
    botSeed: params.botSeed ?? params.name,
    botVariant: params.botVariant,
    jobSummary: card.job.trim() || "Describe what this Bot does.",
    permissionMode: card.permission_mode,
    defaultDevice: params.defaultDeviceName || "Choose each time",
    usualSpace: params.usualSpaceName || "None",
    siteScope,
    listedSites: card.sites.map((site) => site.label || site.origin),
    folders: cardFolders(card.allowed_projects),
    teams: teamNames(card, params.teams),
    dailyLimit: {
      workingTime: formatWorkingTime(card.daily_minutes_limit),
      dollars: formatDollarsCents(card.daily_usd_limit_cents),
    },
    automationsSummary:
      card.automations_summary.length > 0 ? card.automations_summary.join(", ") : "None",
    signature: {
      version: params.cardVersion,
      signerDevice: params.signerDeviceName || "This device",
      signedAt: params.signedAt ?? undefined,
      status: params.status ?? "signed",
    },
  };
}

export function signedBotCardDisplay(
  bot: SignedBotRecord,
  names: {
    defaultDeviceName: string;
    usualSpaceName: string;
    signerDeviceName: string;
    teams?: readonly SpaceTeam[];
  },
): BotCardData {
  const status: BotSignatureStatus = bot.requires_reconfirm
    ? "needs_resign"
    : bot.card_signature
      ? "signed"
      : "unsigned";
  return toBotCardDisplayData({
    name: bot.name,
    botSeed: bot.id,
    botVariant: bot.avatar || undefined,
    card: bot.card,
    defaultDeviceName: names.defaultDeviceName,
    usualSpaceName: names.usualSpaceName,
    teams: names.teams,
    cardVersion: bot.card_version,
    signerDeviceName: names.signerDeviceName,
    signedAt: bot.signed_at,
    status,
  });
}

function normalizePlatform(raw: string | undefined): DevicePlatform {
  const lower = (raw ?? "").toLowerCase();
  if (lower.includes("mac") || lower === "darwin") return "macos";
  if (lower.includes("win")) return "windows";
  if (lower.includes("ios") || lower.includes("iphone") || lower.includes("ipad")) return "ios";
  if (lower.includes("android")) return "android";
  return "linux";
}

/**
 * Adapts `AccountDeviceRow` entries to `TrustedDeviceRecord` while preserving their exact order
 * (never ranking or mutating order) when full trust records haven't loaded yet.
 */
export function fallbackTrustedDevices(
  rows: readonly DeviceRowLike[],
  currentDesktopDeviceId: string | null,
): TrustedDeviceRecord[] {
  return rows.map((row) => {
    const platform = normalizePlatform(row.platform);
    const isCurrent = Boolean(currentDesktopDeviceId && row.id === currentDesktopDeviceId);
    const isMain = "main" in row ? Boolean((row as { main?: boolean }).main) : Boolean(row.is_main);
    return {
      device_id: row.id,
      name: row.name || row.id,
      platform,
      main: isMain,
      remote_control: row.remote_control,
      online: isCurrent || Boolean(row.online),
      host_online: isCurrent || Boolean(row.online),
      confirmed_at: "1970-01-01T00:00:00Z",
      confirmed_by_device_id: "",
      user_present_jkt: "",
      background_jkt: "",
      capabilities: {
        providers: {
          claude: { installed: true, signed_in: true },
          codex: { installed: true, signed_in: true },
        },
        workspace_ids: [],
        browser_available: platform === "macos",
        command_lock:
          platform === "macos"
            ? "macos_seatbelt"
            : platform === "linux"
              ? "linux_landlock"
              : "windows_trial",
        biometric_step_up: platform === "macos",
        misty_version: "",
        supported_ops: [],
      },
      revoked_at: null,
      last_seen_at: row.last_seen_at ?? "",
    };
  });
}
