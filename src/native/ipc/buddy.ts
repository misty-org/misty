import { invoke } from "@/native/invoke";

export type BuddyPermissionKind = "accessibility" | "screenRecording" | "microphone";
export type MicrophonePermissionState =
  | "granted"
  | "denied"
  | "not_determined"
  | "restricted"
  | "unknown";

export interface BuddyPermissions {
  accessibility: boolean;
  screenRecording: boolean;
  microphone?: MicrophonePermissionState;
  osPermissionsRequired: boolean;
  active?: boolean;
  appName?: string;
  appPath?: string;
  bundleId?: string | null;
  isAppBundle?: boolean;
}

export interface ScreenRecordingCheck {
  preflight: boolean;
  captureOk: boolean;
  error: string | null;
  hint: string;
}

export const buddyPermissionsAPI = {
  permissions: () => invoke<BuddyPermissions>("buddy_permission_status"),
  openSettings: (kind: BuddyPermissionKind) =>
    invoke<void>("buddy_open_permission_settings", { kind }),
  requestMicrophone: () =>
    invoke<BuddyPermissions>("buddy_request_microphone_permission"),
  verifyScreenRecording: () =>
    invoke<ScreenRecordingCheck>("buddy_verify_screen_recording"),
  resetPermission: (kind: "accessibility" | "screenRecording") =>
    invoke<void>("buddy_reset_permission", { kind }),
  revealApp: () => invoke<void>("buddy_reveal_app"),
  startAppDrag: () => invoke<void>("buddy_start_app_drag"),
  relaunch: () => invoke<void>("buddy_relaunch"),
  previewCursor: () => invoke<void>("buddy_preview_cursor"),
  stop: () => invoke<void>("buddy_stop"),
};
