import { describe, expect, it } from "vitest";
import { isLoopbackSshHost, isValidRemoteBotHostId } from "./bot_registry";

describe("bot_registry", () => {
  const scope = JSON.stringify(["acct-1", "personal", "win-1", "global"]);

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
});
