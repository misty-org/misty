import { describe, expect, it, vi } from "vitest";

const invokeMock = vi.hoisted(() => vi.fn());
vi.mock("@/native/invoke", () => ({
  invoke: invokeMock,
}));

import { createProjectAccess, resolveProjectTarget } from "./project_access";

describe("project_access", () => {
  it("resolves local, Misty device, and SSH targets", () => {
    expect(resolveProjectTarget("local", "acc-1", "/repo")).toEqual({
      kind: "local",
      account: "acc-1",
      root: "/repo",
    });
    expect(resolveProjectTarget("device:dev-9", "acc-1", "/repo")).toEqual({
      kind: "device",
      account: "acc-1",
      deviceId: "dev-9",
      root: "/repo",
    });
    expect(resolveProjectTarget("ssh:prod-box", "acc-1", "/srv/app")).toEqual({
      kind: "ssh",
      account: "acc-1",
      remote: "prod-box",
      root: "/srv/app",
    });
  });

  it("dispatches typed requests to project_access_call", async () => {
    invokeMock.mockResolvedValueOnce({
      kind: "gitCommits",
      data: [{ sha: "abc1234", shortSha: "abc1234", subject: "Init", author: "Me", dateIso: "", parentIds: [], decorations: "", body: "" }],
    });
    const access = createProjectAccess({ kind: "local", account: "acc", root: "/repo" });
    const commits = await access.gitCommits({ all: true, limit: 50 });
    expect(commits).toHaveLength(1);
    expect(invokeMock).toHaveBeenCalledWith("project_access_call", {
      target: { kind: "local", account: "acc", root: "/repo" },
      request: { op: "gitCommits", limit: 50, offset: 0, all: true, anchor: null },
    });
  });
});
