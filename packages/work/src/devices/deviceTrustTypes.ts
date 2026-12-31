export type DevicePlatform = "macos" | "windows" | "linux" | "ios" | "android";

export type DeviceProviderAuthState = "signed_in" | "signed_out" | "expired" | "unknown";

export type DeviceProviderCapability = {
  installed: boolean;
  signed_in: boolean;
  auth_state?: DeviceProviderAuthState;
  version?: string;
};

export type DeviceCapabilities = {
  schema_version?: number;
  updated_at_ms?: number;
  arch?: string;
  headless?: boolean;
  providers: Record<string, DeviceProviderCapability>;
  mcp_servers?: string[];
  workspace_ids: string[];
  browser_available: boolean;
  command_lock: "macos_seatbelt" | "linux_landlock" | "windows_trial" | "none";
  biometric_step_up: boolean;
  misty_version: string;
  supported_ops: string[];
};

export type TrustedDeviceRecord = {
  device_id: string;
  name: string;
  platform: DevicePlatform;
  main: boolean;
  remote_control: boolean;
  online: boolean;
  host_online: boolean;
  confirmed_at: string | null;
  confirmed_by_device_id: string;
  user_present_jkt: string;
  background_jkt: string;
  capabilities: DeviceCapabilities;
  revoked_at: string | null;
  last_seen_at: string;
};

export type DeviceConfirmationRequest = {
  id: string;
  target_device_id: string;
  target_name: string;
  target_platform: DevicePlatform;
  user_present_jkt?: string;
  background_jkt?: string;
  short_code?: string;
  state: "pending" | "confirmed" | "refused" | "expired";
  confirmed_by_device_id: string;
  signed_note: string;
  expires_at: string;
  confirmed_at: string | null;
  created_at: string;
};

export type AccountRecoveryRequest = {
  id: string;
  new_device_id: string;
  new_device_name: string;
  new_device_platform: DevicePlatform;
  state: "waiting" | "completed" | "canceled";
  ready_at: string;
  completed_at: string | null;
  canceled_at: string | null;
  created_at: string;
};

export type AccountBotControls = {
  stop_all_bots_epoch: number;
  stop_all_bots_at: string | null;
  bots_require_reconfirm: boolean;
  bot_to_bot_enabled: boolean;
  global_daily_minutes_limit: number;
  updated_at: string;
};
