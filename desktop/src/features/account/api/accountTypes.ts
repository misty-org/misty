import type { DeviceCapabilitiesRow } from "@misty/work/devices/deviceRows";
import type { AvatarDecoration } from "@/shared/lib/avatarDecoration";

export interface AccountAuthUser {
  provider?: "misty" | "google";
  id: string;
  username: string;
  email: string;
}

export interface AccountMeResponse {
  provider?: "misty" | "google";
  id: string;
  username: string;
  email: string;
  avatar_version?: number;
  avatar_decoration?: AvatarDecoration;
  banner_version?: number;
  display_name?: string;
  about_me?: string;
  pronouns?: string;
  share_activity?: boolean;
  buddy_name?: string;
  created_at: string;
  delete_at?: string | null;
  server_owner?: boolean;
  second_factor?: boolean;
}

export interface ServerAlert {
  probe: string;
  title: string;
  detail: string;
  opened_at: string;
}

export interface LoginResponse {
  provider?: "misty" | "google";
  id?: string;
  user_id?: string;
  username: string;
  email: string;
}

export interface SetupKeyResponse extends LoginResponse {
  password_reset_token?: string;
}

export interface AccountSessionRow {
  id: string;
  name: string;
  client: string;
  platform: string;
  app_version: string;
  device_id?: string;
  second_factor: boolean;
  created_at: string;
  last_used_at: string;
  expires_at: string;
  current: boolean;
}

export interface AccountDeviceRow {
  id: string;
  name: string;
  platform: string;
  online: boolean;
  host_online?: boolean;
  remote_control: boolean;
  main: boolean;
  confirmed_at?: string | null;
  confirmed_by_device_id?: string;
  user_present_jkt?: string;
  background_jkt?: string;
  capabilities?: DeviceCapabilitiesRow;
  revoked_at?: string | null;
  last_seen_at?: string;
}
