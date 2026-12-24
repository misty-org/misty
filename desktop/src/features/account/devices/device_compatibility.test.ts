import { describe, expect, it } from "vitest";
import type { AccountDeviceRow } from "@/features/account/api/account_types";
import {
  checkDeviceRunnable,
  compatibleComputers,
  isComputerPlatform,
  listReachableComputers,
  listUnifiedDevices,
  toUnifiedDevice,
} from "./device_compatibility";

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

  it("treats the current signed-in device as runnable without requiring remote_control", () => {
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
    expect(checkDeviceRunnable(mac)).toEqual({ runnable: true });
  });

  it("requires host_online and remote_control for non-current remote computers", () => {
    const remoteBlocked = toUnifiedDevice(
      dev({
        id: "dev_box",
        name: "Homelab",
        platform: "linux",
        online: true,
        host_online: true,
        remote_control: false,
      }),
      "dev_mac",
    );
    expect(checkDeviceRunnable(remoteBlocked).runnable).toBe(false);

    const remoteReady = toUnifiedDevice(
      dev({
        id: "dev_box_ok",
        name: "Build Box",
        platform: "linux",
        online: true,
        host_online: true,
        remote_control: true,
      }),
      "dev_mac",
    );
    expect(checkDeviceRunnable(remoteReady)).toEqual({ runnable: true });
  });

  it("blocks offline, removed, phone, and missing-engine targets", () => {
    expect(checkDeviceRunnable(undefined).runnable).toBe(false);

    const offline = toUnifiedDevice(
      dev({ id: "dev_off", name: "Mini", online: false, host_online: false, remote_control: true }),
      "dev_mac",
    );
    expect(checkDeviceRunnable(offline).runnable).toBe(false);

    const revoked = toUnifiedDevice(
      dev({
        id: "dev_rev",
        name: "Lost Mac",
        online: true,
        host_online: true,
        remote_control: true,
        revoked_at: "2026-12-22T00:00:00Z",
      }),
      "dev_mac",
    );
    expect(checkDeviceRunnable(revoked).runnable).toBe(false);

    const phone = toUnifiedDevice(
      dev({ id: "dev_ios", name: "iPhone", platform: "ios", online: true, host_online: true }),
      "dev_mac",
    );
    expect(checkDeviceRunnable(phone).runnable).toBe(false);

    const online = toUnifiedDevice(
      dev({ id: "dev_mac", name: "Mac", online: true, host_online: true, remote_control: true }),
      "dev_mac",
    );
    expect(
      checkDeviceRunnable(online, { engine: "codex", installedEngines: ["claude"] }).runnable,
    ).toBe(false);
    expect(
      checkDeviceRunnable(online, { engine: "claude", installedEngines: ["claude"] }).runnable,
    ).toBe(true);
  });

  it("lists ONLY reachable confirmed computers in original order without ranking or auto-picking", () => {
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

    const runnable = compatibleComputers(list, "dev_me");
    expect(runnable.map((d) => d.id)).toEqual(["dev_linux", "dev_main", "dev_me"]);

    const picker = listReachableComputers(list, {
      currentDesktopDeviceId: "dev_me",
      needsBrowser: true,
    });
    expect(picker.map((entry) => entry.device.device_id)).toEqual([
      "dev_linux",
      "dev_main",
      "dev_me",
    ]);
    expect(picker[0]?.unmetReasons).toContain("Websites need a Mac");
  });
});
