import { invoke } from "@/native/invoke";

export interface ComputerUsePermissions {
  accessibility: boolean;
  screenRecording: boolean;
  osPermissionsRequired: boolean;
  active?: boolean;
}

export const computerUseAPI = {
  permissions: () => invoke<ComputerUsePermissions>("computer_use_permission_status"),
  openSettings: (kind: "accessibility" | "screenRecording") =>
    invoke<void>("computer_use_open_permission_settings", { kind }),
  stop: () => invoke<void>("computer_use_stop"),
};
