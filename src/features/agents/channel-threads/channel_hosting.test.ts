import { describe, expect, it } from "vitest";
import {
  deviceDisplayLabel,
  resolveChannelDevice,
  type ChannelDevice,
  type ChannelDevicesResult,
} from "./channel_hosting";

function makeDevice(overrides: Partial<ChannelDevice> = {}): ChannelDevice {
  return {
    id: "dev_00000000-0000-0000-0000-000000000001",
    name: "MacBook Pro",
    owner_user_id: "user_ana",
    owner_name: "Ana",
    platform: "macos",
    online: true,
    take_runs: true,
    hosting_mode: "supervised",
    ready: true,
    is_default: false,
    is_own: false,
    ...overrides,
  };
}

describe("resolveChannelDevice", () => {
  it("1. uses the device the person picked when ready", () => {
    const ana = makeDevice({ id: "dev_ana", is_default: true });
    const ben = makeDevice({
      id: "dev_ben",
      name: "Studio",
      owner_user_id: "user_ben",
      owner_name: "Ben",
    });
    const result: ChannelDevicesResult = {
      default_device_id: "dev_ana",
      devices: [ana, ben],
    };
    expect(resolveChannelDevice(result, "dev_ben")).toEqual({
      status: "selected",
      device: ben,
    });
  });

  it("2. uses the channel default device when ready and nothing picked", () => {
    const ana = makeDevice({ id: "dev_ana", is_default: true });
    const own = makeDevice({
      id: "dev_me",
      owner_user_id: "user_me",
      owner_name: "Me",
      is_own: true,
      take_runs: false,
    });
    const result: ChannelDevicesResult = {
      default_device_id: "dev_ana",
      devices: [ana, own],
    };
    expect(resolveChannelDevice(result, undefined, "dev_me")).toEqual({
      status: "selected",
      device: ana,
    });
  });

  it("3. falls back to own computer when no default is set and own computer is ready", () => {
    const own = makeDevice({
      id: "dev_me",
      owner_user_id: "user_me",
      owner_name: "Me",
      is_own: true,
      take_runs: false,
    });
    const ana = makeDevice({ id: "dev_ana" });
    const result: ChannelDevicesResult = { devices: [ana, own] };
    expect(resolveChannelDevice(result, undefined, "dev_me")).toEqual({
      status: "selected",
      device: own,
    });
  });

  it("4. asks which ready device when default is offline (even if another host is ready)", () => {
    const anaOffline = makeDevice({
      id: "dev_ana",
      online: false,
      ready: false,
      reason: "offline",
      is_default: true,
    });
    const ben = makeDevice({
      id: "dev_ben",
      name: "iMac",
      owner_user_id: "user_ben",
      owner_name: "Ben",
    });
    const result: ChannelDevicesResult = {
      default_device_id: "dev_ana",
      devices: [anaOffline, ben],
    };
    expect(resolveChannelDevice(result)).toEqual({
      status: "needs_device",
      readyDevices: [ben],
    });
  });

  it("returns none when no device is ready (member with no engine, host offline)", () => {
    const anaOffline = makeDevice({
      id: "dev_ana",
      online: false,
      ready: false,
      reason: "offline",
    });
    const ownNoEngine = makeDevice({
      id: "dev_me",
      is_own: true,
      ready: false,
      reason: "engine_not_ready",
    });
    const result: ChannelDevicesResult = { devices: [anaOffline, ownNoEngine] };
    expect(resolveChannelDevice(result)).toEqual({ status: "none" });
  });

  it("formats display labels cleanly", () => {
    expect(deviceDisplayLabel(makeDevice({ is_own: true, name: "Work Mac" }))).toBe("Work Mac");
    expect(
      deviceDisplayLabel(makeDevice({ is_own: false, owner_name: "Ana", name: "MacBook" })),
    ).toBe("Ana's MacBook");
  });
});
