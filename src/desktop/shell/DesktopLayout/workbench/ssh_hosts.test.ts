import { describe, expect, it, vi } from "vitest";
import {
  addForwardedPort,
  executionHostLabel,
  formatPortForwardCommand,
  listActivePortForwards,
  removeForwardedPort,
  saveSshRemote,
  startPortForward,
  stopPortForward,
  validatePort,
  validateSshTarget,
} from "./ssh_hosts";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@/native/invoke", () => ({ invoke: mocks.invoke }));

describe("ssh_hosts", () => {
  it("validates SSH targets and rejects flag injection", () => {
    expect(validateSshTarget("dev@buildbox.internal")).toBe("dev@buildbox.internal");
    expect(validateSshTarget("10.0.0.12")).toBe("10.0.0.12");
    expect(validateSshTarget("-oProxyCommand=sh")).toBeNull();
    expect(validateSshTarget("dev@host -L 1234:127.0.0.1:80")).toBeNull();
    expect(validateSshTarget("host\nrm -rf /")).toBeNull();
    expect(validateSshTarget("")).toBeNull();
  });

  it("validates port ranges and formats safe SSH tunnel commands", () => {
    expect(validatePort(1024)).toBe(true);
    expect(validatePort(65535)).toBe(true);
    expect(validatePort(80)).toBe(false);
    expect(validatePort(70000)).toBe(false);
    expect(validatePort(3000.5)).toBe(false);

    expect(formatPortForwardCommand("dev@box", 5173, 3000)).toBe(
      "ssh -N -L 5173:127.0.0.1:3000 dev@box",
    );
    expect(() => formatPortForwardCommand("-oProxyCommand=evil", 5173, 3000)).toThrow();
    expect(() => formatPortForwardCommand("dev@box", 22, 3000)).toThrow();
  });

  it("saves validated SSH remotes via host_remotes_save", async () => {
    mocks.invoke.mockResolvedValueOnce([]);
    await saveSshRemote({ name: "Buildbox", target: "dev@buildbox", forwardAgent: true });
    expect(mocks.invoke).toHaveBeenCalledWith("host_remotes_save", {
      name: "Buildbox",
      target: "dev@buildbox",
      forwardAgent: true,
      session: null,
    });
    expect(() => saveSshRemote({ name: "Bad", target: "-oProxyCommand=id" })).toThrow();
  });

  it("formats execution host labels and persists forwarded ports", () => {
    expect(executionHostLabel("local", [], [])).toBe("This machine");
    expect(executionHostLabel("ssh:Buildbox", [{ name: "Buildbox", target: "dev@box" }], [])).toBe(
      "Buildbox",
    );
    expect(executionHostLabel("device:d1", [], [{ id: "d1", name: "Mac Studio" }])).toBe(
      "Mac Studio",
    );

    const rule = addForwardedPort("scope-test", {
      hostId: "ssh:Buildbox",
      target: "dev@box",
      localPort: 8080,
      remotePort: 3000,
    });
    expect(rule.localPort).toBe(8080);
    removeForwardedPort("scope-test", rule.id);
  });

  it("lists, starts, and stops managed SSH port forwards via host commands", async () => {
    mocks.invoke.mockResolvedValueOnce([]);
    expect(await listActivePortForwards()).toEqual([]);
    expect(mocks.invoke).toHaveBeenCalledWith("host_remote_forward_list");

    mocks.invoke.mockResolvedValueOnce({
      id: "fwd-1",
      target: "dev@box",
      localPort: 8080,
      remotePort: 3000,
      pid: 4242,
    });
    const started = await startPortForward({
      id: "fwd-1",
      target: "dev@box",
      localPort: 8080,
      remotePort: 3000,
    });
    expect(started.pid).toBe(4242);
    expect(mocks.invoke).toHaveBeenCalledWith("host_remote_forward_start", {
      id: "fwd-1",
      target: "dev@box",
      localPort: 8080,
      remotePort: 3000,
    });

    expect(() =>
      startPortForward({
        id: "fwd-bad",
        target: "-oProxyCommand=id",
        localPort: 8080,
        remotePort: 3000,
      }),
    ).toThrow();

    mocks.invoke.mockResolvedValueOnce(true);
    expect(await stopPortForward("fwd-1")).toBe(true);
    expect(mocks.invoke).toHaveBeenCalledWith("host_remote_forward_stop", { id: "fwd-1" });
  });
});
