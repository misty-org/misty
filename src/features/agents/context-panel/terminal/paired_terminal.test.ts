import { beforeEach, describe, expect, it, vi } from "vitest";
import { requireMachine } from "./paired_terminal";

const state = vi.hoisted(() => ({
  account: "acct-1",
  signedIn: true,
  profileId: "prof-1",
  windowId: "win-1",
  spaceId: null as string | null,
  devices: [
    { id: "dev-1", name: "Studio", online: true, remote_control: true },
    { id: "dev-off", name: "Laptop", online: false, remote_control: true },
    { id: "dev-noctrl", name: "Mini", online: true, remote_control: false },
  ],
}));

vi.mock("@/features/account", () => ({
  hostAttachTerminal: vi.fn(),
  hostTerminalClose: vi.fn(),
  hostTerminalInput: vi.fn(),
  hostTerminalResize: vi.fn(),
  hostTransport: vi.fn(),
  useRemoteDevicesStore: {
    getState: () => ({ devices: state.devices }),
  },
}));

vi.mock("@/features/app-windows", () => ({
  spaceWindow: () => ({ spaceId: state.spaceId }),
  useProfileWindowStore: {
    getState: () => ({ profile: { id: state.profileId }, windowId: state.windowId }),
  },
}));

vi.mock("@/features/agents/personal/agent_account", () => ({
  agentAccountId: () => state.account,
  isSignedIn: () => state.signedIn,
}));

describe("requireMachine", () => {
  beforeEach(() => {
    state.account = "acct-1";
    state.signedIn = true;
    state.profileId = "prof-1";
    state.windowId = "win-1";
    state.spaceId = null;
  });

  it("allows global Work scope even when a Shared Space is active in Chats/Library", () => {
    state.spaceId = "space-team-1";
    const globalScope = JSON.stringify(["acct-1", "prof-1", "win-1", "global"]);
    expect(() => requireMachine(globalScope, { id: "dev-1", name: "Studio" })).not.toThrow();
  });

  it("allows legacy null personal scope only when spaceWindow().spaceId is null", () => {
    const personalScope = JSON.stringify(["acct-1", "prof-1", "win-1", null]);
    expect(() => requireMachine(personalScope, { id: "dev-1", name: "Studio" })).not.toThrow();

    state.spaceId = "space-team-1";
    expect(() => requireMachine(personalScope, { id: "dev-1", name: "Studio" })).toThrow(
      /Personal workspace/,
    );
  });

  it("rejects Shared Space scope, mismatched owner, and signed-out state", () => {
    const spaceScope = JSON.stringify(["acct-1", "prof-1", "win-1", "space-team-1"]);
    expect(() => requireMachine(spaceScope, { id: "dev-1", name: "Studio" })).toThrow();

    const otherAccountScope = JSON.stringify(["acct-2", "prof-1", "win-1", "global"]);
    expect(() => requireMachine(otherAccountScope, { id: "dev-1", name: "Studio" })).toThrow();

    state.signedIn = false;
    const globalScope = JSON.stringify(["acct-1", "prof-1", "win-1", "global"]);
    expect(() => requireMachine(globalScope, { id: "dev-1", name: "Studio" })).toThrow();
  });

  it("rejects offline or non-remote-control hosts", () => {
    const globalScope = JSON.stringify(["acct-1", "prof-1", "win-1", "global"]);
    expect(() => requireMachine(globalScope, { id: "dev-off", name: "Laptop" })).toThrow(
      /disconnected/,
    );
    expect(() => requireMachine(globalScope, { id: "dev-noctrl", name: "Mini" })).toThrow(
      /disconnected/,
    );
  });
});
