import { describe, expect, it } from "vitest";
import type { AccountDeviceRow } from "@/features/account/api/account_types";
import {
  checkDeviceRunnable,
  compatibleComputers,
  isComputerPlatform,
  listUnifiedDevices,
  toUnifiedDevice,
} from "./device_compatibility";

const dev = (
  overrides: Partial<AccountDeviceRow> & Pick<AccountDeviceRow, "id">,
): AccountDeviceRow => ({
  name: overrides.id,
  platform: "macos",
  online: false,
  remote_control: false,
  is_main: false,
  ...overrides,
});

describe("device_compatibility", () => {
  it("classifies computers vs phones by platform", () => {
    expect(isComputerPlatform("macos")).toBe(true);
    expect(isComputerPlatform("linux")).toBe(true);
    expect(isComputerPlatform("windows")).toBe(true);
    expect(isComputerPlatform("ios")).toBe(false);
    expect(isComputerPlatform("android")).toBe(false);
  });

  it("treats the current signed-in device as online without requiring remote_control", () => {
    const mac = toUnifiedDevice(
      dev({ id: "dev_mac", name: "Mac", platform: "macos", online: false, remote_control: false }),
      "dev_mac",
    );
    expect(mac.isCurrent).toBe(true);
    expect(mac.online).toBe(true);
    expect(checkDeviceRunnable(mac)).toEqual({ runnable: true });
  });

  it("treats any online signed-in computer as runnable without remote_control", () => {
    const linux = toUnifiedDevice(
      dev({
        id: "dev_box",
        name: "Homelab",
        platform: "linux",
        online: true,
        remote_control: false,
      }),
      "dev_mac",
    );
    expect(checkDeviceRunnable(linux)).toEqual({ runnable: true });
  });

  it("blocks offline, removed, phone, and missing-engine targets", () => {
    expect(checkDeviceRunnable(undefined).runnable).toBe(false);

    const offline = toUnifiedDevice(dev({ id: "dev_off", name: "Mini", online: false }), "dev_mac");
    expect(checkDeviceRunnable(offline).runnable).toBe(false);

    const phone = toUnifiedDevice(
      dev({ id: "dev_ios", name: "iPhone", platform: "ios", online: true }),
      "dev_mac",
    );
    expect(checkDeviceRunnable(phone).runnable).toBe(false);

    const online = toUnifiedDevice(dev({ id: "dev_mac", name: "Mac", online: true }), "dev_mac");
    expect(
      checkDeviceRunnable(online, { engine: "codex", installedEngines: ["claude"] }).runnable,
    ).toBe(false);
    expect(
      checkDeviceRunnable(online, { engine: "claude", installedEngines: ["claude"] }).runnable,
    ).toBe(true);
  });

  it("sorts unified devices cleanly and filters compatible computers", () => {
    const list = [
      dev({ id: "dev_phone", name: "iPhone", platform: "ios", online: true }),
      dev({ id: "dev_off", name: "Archive", platform: "linux", online: false }),
      dev({ id: "dev_main", name: "Studio", platform: "macos", online: true, is_main: true }),
      dev({ id: "dev_me", name: "Laptop", platform: "macos", online: false }),
    ];
    const unified = listUnifiedDevices(list, "dev_me");
    expect(unified.map((d) => d.id)).toEqual(["dev_me", "dev_main", "dev_off", "dev_phone"]);

    const runnable = compatibleComputers(list, "dev_me");
    expect(runnable.map((d) => d.id)).toEqual(["dev_me", "dev_main"]);
  });
});
