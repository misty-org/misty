import type { DevicePlatform, TrustedDeviceRecord } from "./device_trust_types";

export interface DevicePickerRequirements {
  /** Current desktop computer ID, which is always reachable on itself even if remote_control is off. */
  currentDesktopDeviceId?: string | null;
  /** Provider ID required for the job (e.g. "codex", "claude", "gemini"). */
  provider?: string;
  /** Project/workspace ID required on the device. */
  workspaceId?: string;
  /** The computer the project's folder is linked on. It has the project, whatever it last reported. */
  workspaceDeviceId?: string | null;
  /** Whether the job requires the macOS embedded browser for websites. */
  needsBrowser?: boolean;
  /** Whether the job requires Misty's locked command sandbox. */
  needsCommandLock?: boolean;
  /** Website origins the Bot needs signed-in access to on the chosen device. */
  requiredSiteOrigins?: readonly string[];
  /** Per-device list of site origins where this Bot is already signed in. */
  signedInSitesByDevice?: Readonly<Record<string, readonly string[]>>;
  /** Whether unconfirmed devices must be excluded (defaults to true). */
  requireConfirmed?: boolean;
}

export interface ReachableDeviceOption {
  device: TrustedDeviceRecord;
  eligible: boolean;
  /** Greyed-out unmet prerequisite messages (empty when eligible). */
  unmetReasons: string[];
}

const COMPUTER_PLATFORMS: ReadonlySet<DevicePlatform> = new Set(["macos", "windows", "linux"]);

const KNOWN_PROVIDER_NAMES: Readonly<Record<string, string>> = {
  codex: "Codex",
  claude: "Claude",
  gemini: "Gemini",
  opencode: "OpenCode",
  cursor: "Cursor",
};

function formatProviderName(provider: string): string {
  const trimmed = provider.trim();
  const known = KNOWN_PROVIDER_NAMES[trimmed.toLowerCase()];
  if (known) return known;
  return trimmed ? trimmed[0]!.toUpperCase() + trimmed.slice(1) : trimmed;
}

function findProviderStatus(
  providers: Record<string, { installed: boolean; signed_in: boolean }> | undefined,
  providerId: string,
): { installed: boolean; signed_in: boolean } | undefined {
  if (!providers) return undefined;
  if (Object.prototype.hasOwnProperty.call(providers, providerId)) {
    return providers[providerId];
  }
  const needle = providerId.toLowerCase();
  for (const [key, value] of Object.entries(providers)) {
    if (key.toLowerCase() === needle) return value;
  }
  return undefined;
}

function normalizeOrigin(origin: string): string {
  return origin.trim().replace(/\/+$/, "").toLowerCase();
}

/**
 * Lists ONLY reachable computers (`host_online && remote_control`, or the current desktop computer)
 * in their original order. NEVER ranks computers and NEVER auto-picks one.
 * Annotates greyed-out unmet prerequisites so the owner can choose explicitly.
 */
export function listReachableDevices(
  devices: readonly TrustedDeviceRecord[],
  requirements: DevicePickerRequirements = {},
): ReachableDeviceOption[] {
  const requireConfirmed = requirements.requireConfirmed !== false;
  const currentDesktopId = requirements.currentDesktopDeviceId?.trim() || null;
  const provider = requirements.provider?.trim() || "";
  const workspaceId = requirements.workspaceId?.trim() || "";
  const requiredOrigins = (requirements.requiredSiteOrigins ?? [])
    .map(normalizeOrigin)
    .filter(Boolean);

  const reachable: ReachableDeviceOption[] = [];

  for (const device of devices) {
    if (!COMPUTER_PLATFORMS.has(device.platform)) continue;
    if (device.revoked_at !== null) continue;
    if (requireConfirmed && device.confirmed_at === null) continue;

    const isCurrentDesktop = currentDesktopId !== null && device.device_id === currentDesktopId;
    const isRemotelyReachable = device.host_online && device.remote_control;
    if (!isCurrentDesktop && !isRemotelyReachable) continue;

    const name = device.name.trim() || device.device_id;
    const unmetReasons: string[] = [];

    if (provider) {
      const label = formatProviderName(provider);
      const status = findProviderStatus(device.capabilities?.providers, provider);
      if (!status || !status.installed) {
        unmetReasons.push(`${label} isn't installed`);
      } else if (!status.signed_in) {
        unmetReasons.push(`Sign in to ${label} there`);
      }
    }

    if (workspaceId && device.device_id !== requirements.workspaceDeviceId) {
      const workspaces = device.capabilities?.workspace_ids ?? [];
      if (!workspaces.includes(workspaceId)) {
        unmetReasons.push(`This project isn't on ${name}`);
      }
    }

    if (requirements.needsBrowser) {
      if (device.platform !== "macos" || !device.capabilities?.browser_available) {
        unmetReasons.push("Websites need a Mac");
      }
    }

    if (requirements.needsCommandLock) {
      const lock = device.capabilities?.command_lock ?? "none";
      if (lock === "none") {
        unmetReasons.push("Command lock isn't available there");
      }
    }

    if (requiredOrigins.length > 0) {
      const signedIn = new Set(
        (requirements.signedInSitesByDevice?.[device.device_id] ?? []).map(normalizeOrigin),
      );
      const missingSite = requiredOrigins.some((origin) => !signedIn.has(origin));
      if (missingSite) {
        unmetReasons.push(`Needs sign-in on ${name}`);
      }
    }

    reachable.push({
      device,
      eligible: unmetReasons.length === 0,
      unmetReasons,
    });
  }

  return reachable;
}
