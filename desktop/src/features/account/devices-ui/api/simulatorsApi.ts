import { invoke } from "@api/native/invoke";

export interface SimulatorDevice {
  id: string;
  name: string;
  platform: "ios_simulator" | "ios_physical" | "android_emulator" | "android_physical";
  state: string;
  runtime: string;
  hostDeviceId?: string;
  supportsTouch?: boolean;
  supportsNavigation?: boolean;
  transportId?: number;
  supportsFramePreview?: boolean;
  serveSimInstalled?: boolean;
}
export type SimulatorAction =
  | "boot"
  | "shutdown"
  | "home"
  | "rotate"
  | "open_url"
  | "launch_app"
  | "live_screenshot"
  | "screenshot"
  | "tap"
  | "swipe";

export const simulatorsAPI = {
  list: () => invoke<SimulatorDevice[]>("devices_simulators_list"),
  installServeSim: () => invoke<string>("devices_install_serve_sim"),
  action: (
    platform: SimulatorDevice["platform"],
    deviceId: string,
    action: SimulatorAction,
    value?: string,
    transportId?: number,
  ) =>
    invoke<string>("devices_simulator_action", {
      platform,
      deviceId,
      action,
      value: value ?? null,
      ...(transportId !== undefined &&
      ["tap", "swipe", "live_screenshot", "home", "rotate"].includes(action)
        ? { transportId }
        : {}),
    }),
};
