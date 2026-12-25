import { describe, expect, it } from "vitest";
import { listReachableDevices } from "./device_picker";
import type { TrustedDeviceRecord } from "./device_trust_types";

function makeDevice(overrides: Partial<TrustedDeviceRecord> = {}): TrustedDeviceRecord {
  return {
    device_id: "dev_mac",
    name: "MacBook",
    platform: "macos",
    main: true,
    remote_control: true,
    online: true,
    host_online: true,
    confirmed_at: "2026-12-20T00:00:00Z",
    confirmed_by_device_id: "dev_mac",
    user_present_jkt: "jkt_up",
    background_jkt: "jkt_bg",
    capabilities: {
      providers: {
        claude: { installed: true, signed_in: true },
        codex: { installed: true, signed_in: true },
      },
      workspace_ids: ["ws_app"],
      browser_available: true,
      command_lock: "macos_seatbelt",
      biometric_step_up: true,
      misty_version: "1.0.0",
      supported_ops: ["bot.job"],
    },
    revoked_at: null,
    last_seen_at: "2026-12-23T12:00:00Z",
    ...overrides,
  };
}

describe("listReachableDevices", () => {
  it("lists ONLY reachable confirmed computers and preserves input order without ranking or auto-picking", () => {
    const linuxBox = makeDevice({
      device_id: "dev_linux",
      name: "Workstation",
      platform: "linux",
      main: false,
      capabilities: {
        providers: { claude: { installed: true, signed_in: true } },
        workspace_ids: ["ws_app"],
        browser_available: false,
        command_lock: "linux_landlock",
        biometric_step_up: false,
        misty_version: "1.0.0",
        supported_ops: [],
      },
    });
    const macBook = makeDevice({ device_id: "dev_mac", name: "MacBook" });
    const offlineMac = makeDevice({ device_id: "dev_off", name: "Studio", host_online: false });
    const remoteOff = makeDevice({
      device_id: "dev_local_only",
      name: "Mini",
      host_online: true,
      remote_control: false,
    });
    const phone = makeDevice({ device_id: "dev_ios", name: "iPhone", platform: "ios" });
    const unconfirmed = makeDevice({
      device_id: "dev_new",
      name: "Unconfirmed",
      confirmed_at: null,
    });
    const revoked = makeDevice({
      device_id: "dev_rev",
      name: "Lost Mac",
      revoked_at: "2026-12-22T00:00:00Z",
    });

    const list = listReachableDevices(
      [linuxBox, offlineMac, remoteOff, phone, unconfirmed, revoked, macBook],
      { currentDesktopDeviceId: "dev_local_only" },
    );

    // Preserves input order: linuxBox, remoteOff (current desktop), macBook. Never reorders by main or capability!
    expect(list.map((entry) => entry.device.device_id)).toEqual([
      "dev_linux",
      "dev_local_only",
      "dev_mac",
    ]);
    expect(list.every((entry) => entry.eligible)).toBe(true);
  });

  it("annotates every unmet prerequisite with exact greyed-out user copy", () => {
    const macBook = makeDevice({
      device_id: "dev_mac",
      name: "MacBook",
      capabilities: {
        providers: {
          codex: { installed: false, signed_in: false },
          claude: { installed: true, signed_in: false },
        },
        workspace_ids: ["ws_other"],
        browser_available: true,
        command_lock: "macos_seatbelt",
        biometric_step_up: true,
        misty_version: "1.0.0",
        supported_ops: [],
      },
    });

    const winBox = makeDevice({
      device_id: "dev_win",
      name: "Desktop PC",
      platform: "windows",
      capabilities: {
        providers: {
          claude: { installed: true, signed_in: true },
        },
        workspace_ids: ["ws_app"],
        browser_available: false,
        command_lock: "none",
        biometric_step_up: false,
        misty_version: "1.0.0",
        supported_ops: [],
      },
    });

    const codexResult = listReachableDevices([macBook], {
      provider: "codex",
      workspaceId: "ws_app",
      requiredSiteOrigins: ["https://canvas.university.edu"],
      signedInSitesByDevice: { dev_mac: [] },
    });
    expect(codexResult).toHaveLength(1);
    expect(codexResult[0]!.eligible).toBe(false);
    expect(codexResult[0]!.unmetReasons).toEqual([
      "Codex isn't installed",
      "This project isn't on MacBook",
      "Needs sign-in on MacBook",
    ]);

    const claudeResult = listReachableDevices([macBook, winBox], {
      provider: "claude",
      needsBrowser: true,
      needsCommandLock: true,
    });
    expect(claudeResult[0]!.eligible).toBe(false);
    expect(claudeResult[0]!.unmetReasons).toEqual(["Sign in to Claude there"]);
    expect(claudeResult[1]!.eligible).toBe(false);
    expect(claudeResult[1]!.unmetReasons).toEqual([
      "Websites need a Mac",
      "Command lock isn't available there",
    ]);
  });

  it("takes the computer the folder is linked on as having the project", () => {
    const { capabilities } = makeDevice();
    const unreported = { ...capabilities, workspace_ids: [] };
    const list = listReachableDevices(
      [
        makeDevice({ capabilities: unreported }),
        makeDevice({ device_id: "dev_other", name: "Studio", capabilities: unreported }),
      ],
      { provider: "claude", workspaceId: "ws_app", workspaceDeviceId: "dev_mac" },
    );
    expect(list.map((entry) => entry.unmetReasons)).toEqual([[], ["This project isn't on Studio"]]);
  });

  it("marks device eligible when all required origins and capabilities match", () => {
    const macBook = makeDevice();
    const res = listReachableDevices([macBook], {
      provider: "claude",
      workspaceId: "ws_app",
      needsBrowser: true,
      needsCommandLock: true,
      requiredSiteOrigins: ["https://portal.example.com/"],
      signedInSitesByDevice: { dev_mac: ["https://portal.example.com"] },
    });
    expect(res).toHaveLength(1);
    expect(res[0]!.eligible).toBe(true);
    expect(res[0]!.unmetReasons).toEqual([]);
  });
});
