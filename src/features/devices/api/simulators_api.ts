import { invoke } from "@/native/invoke";

export interface SimulatorDevice {
  id: string;
  name: string;
  platform: "ios_simulator" | "android_emulator" | "android_physical";
  state: string;
  runtime: string;
}

export const simulatorsAPI = {
  list: () => invoke<SimulatorDevice[]>("devices_simulators_list"),
  action: (
    platform: SimulatorDevice["platform"],
    deviceId: string,
    action: "open_url" | "launch_app",
    value?: string,
  ) =>
    invoke<string>("devices_simulator_action", {
      platform,
      deviceId,
      action,
      value: value ?? null,
    }),
};
