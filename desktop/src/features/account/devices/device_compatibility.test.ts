import { describe, expect, it } from "vitest";
import type { AccountDeviceRow } from "@/features/account/api/account_types";
import { isComputerPlatform, listUnifiedDevices, toUnifiedDevice } from "./device_compatibility";

const dev = (
  overrides: Partial<AccountDeviceRow> & Pick<AccountDeviceRow, "id">,
): AccountDeviceRow => ({
  name: overrides.id,
  platform: "macos",
  online: false,
  host_online: false,
  remote_control: false,
  main: false,
  confirmed_at: "2026-12-20T00:00:00Z",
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

  it("treats the current signed-in device as online", () => {
    const mac = toUnifiedDevice(
      dev({
        id: "dev_mac",
        name: "Mac",
        platform: "macos",
        online: false,
        host_online: false,
        remote_control: false,
      }),
      "dev_mac",
    );
    expect(mac.isCurrent).toBe(true);
    expect(mac.online).toBe(true);
    expect(mac.hostOnline).toBe(true);
  });

  it("lists every device in its original order", () => {
    const list = [
      dev({
        id: "dev_linux",
        name: "Workstation",
        platform: "linux",
        online: true,
        host_online: true,
        remote_control: true,
        main: false,
      }),
      dev({ id: "dev_phone", name: "iPhone", platform: "ios", online: true, host_online: true }),
      dev({
        id: "dev_off",
        name: "Archive",
        platform: "linux",
        online: true,
        host_online: false,
        remote_control: true,
      }),
      dev({
        id: "dev_unconfirmed",
        name: "New Mac",
        platform: "macos",
        online: true,
        host_online: true,
        remote_control: true,
        confirmed_at: null,
      }),
      dev({
        id: "dev_main",
        name: "Studio",
        platform: "macos",
        online: true,
        host_online: true,
        remote_control: true,
        main: true,
      }),
      dev({
        id: "dev_me",
        name: "Laptop",
        platform: "macos",
        online: false,
        host_online: false,
        remote_control: false,
      }),
    ];

    const unified = listUnifiedDevices(list, "dev_me");
    expect(unified.map((d) => d.id)).toEqual([
      "dev_linux",
      "dev_phone",
      "dev_off",
      "dev_unconfirmed",
      "dev_main",
      "dev_me",
    ]);
    expect(unified.find((d) => d.id === "dev_main")?.isMain).toBe(true);
  });
});
