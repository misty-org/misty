import { invoke } from "@/native/invoke";

export type ComputerUsePermissionKind = "accessibility" | "screenRecording" | "microphone";
export type MicrophonePermissionState =
  | "granted"
  | "denied"
  | "not_determined"
  | "restricted"
  | "unknown";

export interface ComputerUsePermissions {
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

export interface ComputerUseAppIdentity {
  appName: string;
  appPath: string;
  executablePath: string;
  bundleId: string | null;
  isAppBundle: boolean;
}

export interface ScreenRecordingCheck {
  preflight: boolean;
  captureOk: boolean;
  error: string | null;
  hint: string;
}

export const computerUseAPI = {
  permissions: () => invoke<ComputerUsePermissions>("computer_use_permission_status"),
  appIdentity: () => invoke<ComputerUseAppIdentity>("computer_use_app_identity"),
  openSettings: (kind: ComputerUsePermissionKind) =>
    invoke<void>("computer_use_open_permission_settings", { kind }),
  requestMicrophone: () =>
    invoke<ComputerUsePermissions>("computer_use_request_microphone_permission"),
  verifyScreenRecording: () =>
    invoke<ScreenRecordingCheck>("computer_use_verify_screen_recording"),
  resetPermission: (kind: "accessibility" | "screenRecording") =>
    invoke<void>("computer_use_reset_permission", { kind }),
  revealApp: () => invoke<void>("computer_use_reveal_app"),
  startAppDrag: () => invoke<void>("computer_use_start_app_drag"),
  relaunch: () => invoke<void>("computer_use_relaunch"),
  openSetup: (step?: ComputerUsePermissionKind | "whisper") =>
    invoke<void>("computer_use_open_setup", { step: step ?? null }),
  previewCursor: () => invoke<void>("computer_use_preview_cursor"),
  stop: () => invoke<void>("computer_use_stop"),
};
