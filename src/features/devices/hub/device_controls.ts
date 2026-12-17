// Device identity and lifecycle adapted from T3 Code apps/web/src/components/
// device/DevicePanel.tsx at 3230a8a3. MIT © 2026 T3 Tools Inc.
import type { HubDevice } from "@misty/ui";
import type { SimulatorDevice, SimulatorAction } from "@/features/devices/api/simulators_api";

export const deviceKey = (d: SimulatorDevice) =>
  JSON.stringify([d.hostDeviceId ?? "local", d.platform, d.id]);
const identifiers = /^[A-Za-z0-9_][A-Za-z0-9_-]*(?:\.[A-Za-z0-9_][A-Za-z0-9_-]*)+$/;
const localPlatforms = new Set([
  "ios_physical",
  "ios_simulator",
  "android_emulator",
  "android_physical",
]);

export function localTargets(list: SimulatorDevice[]) {
  const targets = new Map<string, SimulatorDevice>();
  for (const d of list) {
    if (
      d.hostDeviceId ||
      !localPlatforms.has(d.platform) ||
      !d.id ||
      d.id.startsWith("-") ||
      !/^[a-zA-Z0-9_.:[\]-]{1,255}$/.test(d.id)
    )
      continue;
    targets.set(deviceKey(d), d);
  }
  return targets;
}

export function deviceRow(device: SimulatorDevice): HubDevice {
  const ios = device.platform.startsWith("ios_");
  const physical = device.platform.endsWith("_physical");
  const booted = device.state === "booted";
  const canStart = device.platform === "ios_simulator" && device.state === "shutdown";
  const status =
    device.state === "booting"
      ? "Starting"
      : device.state === "shutting down"
        ? "Stopping"
        : booted
          ? physical
            ? "Connected"
            : "Running"
          : canStart
            ? "Stopped"
            : device.state === "unauthorized"
              ? "Authorize on phone"
              : device.state === "offline"
                ? "Offline"
                : "Disconnected";
  const version = device.runtime
    .replace(/^com\.apple\.CoreSimulator\.SimRuntime\./, "")
    .replace(/^([a-zA-Z]+)-([\d-]+)$/, "$1 $2")
    .replaceAll("-", ".");
  const model = physical ? "Physical device" : ios ? "Simulator" : "Emulator";
  const touch =
    device.supportsTouch && !physical && ios
      ? "points"
      : device.supportsTouch && !ios
        ? "pixels"
        : "none";
  const touchHint =
    physical && ios
      ? "Physical iOS devices support capture and app launch only."
      : device.supportsTouch === undefined
        ? "Update the desktop app to enable verified touch controls."
        : "Install idb and its companion for iOS Simulator gestures, then refresh devices.";
  return {
    key: deviceKey(device),
    name: device.name || device.id,
    platform: ios ? "ios" : "android",
    booted,
    physical,
    status,
    canStart,
    canNavigate: !!device.supportsNavigation && booted && !physical,
    touch,
    touchHint,
    detail: ios ? `${version || "iOS"} ${model.toLowerCase()}` : `${model}, ${device.id}`,
  };
}

export function checkedAction(device: SimulatorDevice, action: SimulatorAction, value?: string) {
  const row = deviceRow(device);
  if (device.hostDeviceId || !localPlatforms.has(device.platform))
    throw new Error("Choose a device on this computer.");
  if (action === "boot") {
    if (!row.canStart) throw new Error("Only stopped iOS simulators can start here.");
    return;
  }
  if (!row.booted) throw new Error("Refresh devices and choose a running device.");
  if (action === "shutdown" && row.physical)
    throw new Error("A physical device cannot be stopped here.");
  if (action === "home" || action === "rotate") {
    const virtual =
      device.platform === "android_emulator"
        ? /^emulator-[1-9]\d{0,4}$/.test(device.id) && Number(device.id.slice(9)) <= 65535
        : device.platform === "ios_simulator" &&
          /^[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12}$/i.test(device.id);
    if (!row.canNavigate || !virtual) throw new Error("Choose a supported local simulator.");
    if (action === "home" && value === undefined) return;
    if (
      action === "rotate" &&
      (value === "portrait" ||
        value === "landscape_left" ||
        (row.platform === "android" && value === "automatic"))
    )
      return value;
    throw new Error("Choose a supported simulator control.");
  }
  if (action === "tap" || action === "swipe") {
    if (row.touch === "none") throw new Error(row.touchHint);
    const coordinates = (value ?? "").trim().split(/[,\s]+/);
    if (
      !(action === "tap"
        ? coordinates.length === 2
        : coordinates.length === 4 || (row.touch === "pixels" && coordinates.length === 5)) ||
      coordinates.some((n) => !/^\d{1,5}$/.test(n) || Number(n) > 65535)
    )
      throw new Error(
        action === "tap"
          ? "Enter two non-negative coordinates, such as 100, 120."
          : "Enter four non-negative coordinates, such as 100, 400, 100, 120.",
      );
    return coordinates.join(",");
  }
  if (action === "launch_app") {
    if (!value || value.length > 255 || !identifiers.test(value))
      throw new Error("Enter an identifier such as com.example.app.");
    return value;
  }
  if (action === "open_url") {
    let url: URL;
    try {
      url = new URL(value ?? "");
    } catch {
      throw new Error("Enter a complete HTTP or HTTPS URL.");
    }
    if (
      !value ||
      value.length > 4096 ||
      !["http:", "https:"].includes(url.protocol) ||
      url.username ||
      url.password ||
      /[\r\n\t]/.test(value)
    )
      throw new Error("Use an HTTP or HTTPS URL without credentials.");
    if (row.platform === "android" && device.supportsTouch === undefined)
      throw new Error("Update the desktop app to open Android links safely.");
    return url.href;
  }
  return;
}
