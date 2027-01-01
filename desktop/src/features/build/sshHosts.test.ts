import { describe, expect, it, vi } from "vitest";
import { saveSshRemote, validateSshTarget } from "./sshHosts";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@api/native/invoke", () => ({ invoke: mocks.invoke }));

describe("ssh_hosts", () => {
  it("validates SSH targets and rejects flag injection", () => {
    expect(validateSshTarget("dev@buildbox.internal")).toBe("dev@buildbox.internal");
    expect(validateSshTarget("10.0.0.12")).toBe("10.0.0.12");
    expect(validateSshTarget("-oProxyCommand=sh")).toBeNull();
    expect(validateSshTarget("dev@host -L 1234:127.0.0.1:80")).toBeNull();
    expect(validateSshTarget("host\nrm -rf /")).toBeNull();
    expect(validateSshTarget("")).toBeNull();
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
});
