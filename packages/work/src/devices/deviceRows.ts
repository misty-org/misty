import type {
  DeviceCapabilities,
  DevicePlatform,
  DeviceProviderAuthState,
  TrustedDeviceRecord,
} from "./deviceTrustTypes";

/** What a computer says about itself, as the server keeps it. */
export interface DeviceCapabilitiesRow {
  schema_version?: number;
  updated_at_ms?: number;
  arch?: string;
  headless?: boolean;
  clis?: {
    id: string;
    installed?: boolean;
    signed_in?: boolean;
    auth_state?: DeviceProviderAuthState;
    version?: string;
  }[];
  mcp_servers?: string[];
  workspace_ids?: string[];
  browser_available?: boolean;
  command_lock?: DeviceCapabilities["command_lock"];
  command_lock_support?: boolean;
  biometric_step_up?: boolean;
  misty_version?: string;
  supported_ops?: string[];
}

/** A device as the server lists it. It leaves out what is empty. */
export interface DeviceRow {
  id: string;
  name?: string;
  platform?: string;
  main?: boolean;
  remote_control?: boolean;
  online?: boolean;
  host_online?: boolean;
  confirmed_at?: string | null;
  confirmed_by_device_id?: string;
  user_present_jkt?: string;
  background_jkt?: string;
  capabilities?: DeviceCapabilitiesRow;
  revoked_at?: string | null;
  last_seen_at?: string;
}

const PLATFORMS: Record<string, DevicePlatform> = {
  macos: "macos",
  darwin: "macos",
  windows: "windows",
  win32: "windows",
  linux: "linux",
  ios: "ios",
  iphone: "ios",
  ipad: "ios",
  android: "android",
};

const LOCKS = {
  macos: "macos_seatbelt",
  linux: "linux_landlock",
  windows: "windows_trial",
} as const;

export function devicePlatform(platform: string | undefined): DevicePlatform {
  const lower = (platform ?? "").trim().toLowerCase();
  return PLATFORMS[lower] ?? (lower === "mobile" || lower === "phone" ? "ios" : "linux");
}

function capabilitiesOf(row: DeviceCapabilitiesRow, platform: DevicePlatform): DeviceCapabilities {
  const fallbackLock = platform === "ios" || platform === "android" ? "none" : LOCKS[platform];
  const commandLock =
    row.command_lock ?? (row.command_lock_support ? fallbackLock : "none");
  return {
    ...(typeof row.schema_version === "number" ? { schema_version: row.schema_version } : {}),
    ...(typeof row.updated_at_ms === "number" ? { updated_at_ms: row.updated_at_ms } : {}),
    ...(typeof row.arch === "string" && row.arch ? { arch: row.arch } : {}),
    ...(typeof row.headless === "boolean" ? { headless: row.headless } : {}),
    providers: Object.fromEntries(
      (row.clis ?? []).map((cli) => [
        cli.id,
        {
          installed: Boolean(cli.installed),
          signed_in: Boolean(cli.signed_in),
          ...(cli.auth_state ? { auth_state: cli.auth_state } : {}),
          ...(cli.version ? { version: cli.version } : {}),
        },
      ]),
    ),
    ...(Array.isArray(row.mcp_servers) ? { mcp_servers: row.mcp_servers } : {}),
    workspace_ids: row.workspace_ids ?? [],
    browser_available: Boolean(row.browser_available),
    command_lock: commandLock,
    biometric_step_up: Boolean(row.biometric_step_up),
    misty_version: row.misty_version ?? "",
    supported_ops: row.supported_ops ?? [],
  };
}

export function trustedDevice(row: DeviceRow): TrustedDeviceRecord {
  const platform = devicePlatform(row.platform);
  return {
    device_id: row.id,
    name: row.name || row.id,
    platform,
    main: Boolean(row.main),
    remote_control: Boolean(row.remote_control),
    online: Boolean(row.online),
    host_online: Boolean(row.host_online ?? row.online),
    confirmed_at: row.confirmed_at || null,
    confirmed_by_device_id: row.confirmed_by_device_id ?? "",
    user_present_jkt: row.user_present_jkt ?? "",
    background_jkt: row.background_jkt ?? "",
    capabilities: capabilitiesOf(row.capabilities ?? {}, platform),
    revoked_at: row.revoked_at || null,
    last_seen_at: row.last_seen_at ?? "",
  };
}
