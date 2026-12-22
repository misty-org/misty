import { beforeEach, describe, expect, it } from "vitest";
import {
  addRemoteBot,
  filterRemoteBotDevices,
  getRemoteBots,
  isLoopbackSshHost,
  isValidRemoteBotHostId,
  remoteBotPath,
  remoteBotRouteId,
  removeRemoteBot,
  updateRemoteBot,
} from "./bot_registry";

describe("bot_registry", () => {
  const scope = JSON.stringify(["acct-1", "personal", "win-1", "global"]);

  beforeEach(() => {
    for (const bot of getRemoteBots(scope)) {
      removeRemoteBot(scope, bot.id);
    }
  });

  it("strictly rejects local, empty, loopback, and current-device host IDs", () => {
    expect(isValidRemoteBotHostId("local")).toBe(false);
    expect(isValidRemoteBotHostId("")).toBe(false);
    expect(isValidRemoteBotHostId("device:")).toBe(false);
    expect(isValidRemoteBotHostId("ssh:")).toBe(false);
    expect(isValidRemoteBotHostId("device:this-mac", "this-mac")).toBe(false);
    expect(isValidRemoteBotHostId("ssh:localhost")).toBe(false);
    expect(isValidRemoteBotHostId("ssh:127.0.0.1")).toBe(false);
    expect(isLoopbackSshHost("dev@::1")).toBe(true);
    expect(isLoopbackSshHost("dev@buildbox")).toBe(false);

    expect(isValidRemoteBotHostId("device:mac-mini", "this-mac")).toBe(true);
    expect(isValidRemoteBotHostId("ssh:buildbox", "this-mac")).toBe(true);
  });

  it("filters out the current device and phones from remote bot devices", () => {
    const devices = [
      {
        id: "this-mac",
        name: "This Mac",
        platform: "macos",
        online: true,
        remote_control: true,
        is_main: true,
      },
      {
        id: "mac-mini",
        name: "Mac mini",
        platform: "macos",
        online: true,
        remote_control: true,
        is_main: false,
      },
      {
        id: "iphone-1",
        name: "iPhone",
        platform: "ios",
        online: true,
        remote_control: false,
        is_main: false,
      },
    ];
    expect(filterRemoteBotDevices(devices, "this-mac").map((d) => d.id)).toEqual(["mac-mini"]);
  });

  it("throws when adding a local or current-device bot and round-trips valid remote bots", () => {
    expect(() =>
      addRemoteBot(scope, { name: "Bad", hostId: "local", hostLabel: "This Mac" }, "this-mac"),
    ).toThrow(/separate remote host/i);
    expect(() =>
      addRemoteBot(
        scope,
        { name: "Self", hostId: "device:this-mac", hostLabel: "This Mac" },
        "this-mac",
      ),
    ).toThrow(/separate remote host/i);

    const created = addRemoteBot(
      scope,
      {
        name: "Runner",
        hostId: "ssh:buildbox",
        hostLabel: "buildbox",
        folder: "/srv/work",
        engine: "claude",
      },
      "this-mac",
    );
    expect(getRemoteBots(scope)).toHaveLength(1);
    expect(remoteBotRouteId(remoteBotPath(created.id, true))).toBe(created.id);

    updateRemoteBot(scope, created.id, { name: "Runner 2", folder: "/srv/work2" });
    expect(getRemoteBots(scope)[0]).toMatchObject({ name: "Runner 2", folder: "/srv/work2" });

    removeRemoteBot(scope, created.id);
    expect(getRemoteBots(scope)).toHaveLength(0);
  });
});
