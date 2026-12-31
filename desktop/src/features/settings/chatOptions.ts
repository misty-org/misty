import { useDevicePreferences } from "./device-preferences/store";

type SideThreadOpenTarget = "panel" | "main";
export function readSideThreadOpenTarget(value: unknown): SideThreadOpenTarget {
  return value === "main" ? "main" : "panel";
}
export function sideThreadOpenTarget() {
  const store = useDevicePreferences.getState();
  return readSideThreadOpenTarget(
    store.ready ? store.state?.values["app.chat.side_thread_open_target"] : undefined,
  );
}
