import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AiInvocationRequest } from "@/features/agents/runs/invocations/invocation_types";
import { startLocalRun } from "./start_run";

const host = vi.hoisted(() => ({
  account: "owner",
  spaces: ["team"],
  order: [] as string[],
  home: vi.fn(),
  grants: vi.fn(),
  build: vi.fn(),
  remember: vi.fn(),
  artifact: vi.fn(),
  invoke: vi.fn(),
}));
vi.mock("@/features/agents/personal/agent_account", () => ({
  agentAccountId: () => host.account,
}));
vi.mock("@/features/agents/local_run", () => ({ rememberRun: host.remember }));
vi.mock("@/features/app-windows", () => ({
  spacesSnapshot: () => ({ spaces: host.spaces.map((id) => ({ id })) }),
}));
vi.mock("@/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/features/agents/runs/invocations/device_run_grants", () => ({
  withDeviceRunGrants: host.grants,
}));
vi.mock("./artifacts", () => ({ rememberArtifactRequest: host.artifact }));
vi.mock("./run_body", () => ({ buildRunBody: host.build }));
vi.mock("./run_identity", () => ({
  runIdFor: async () => "run",
  conversationIdFor: async () => "conversation",
  followAddress: () => "events",
}));
vi.mock("./run_space", () => ({ runHomeSpace: host.home }));

const parent: AiInvocationRequest = {
  mode: "drawer",
  trigger: "message",
  surfaceId: "global",
  agentId: "agent",
  prompt: "Review",
  context: [],
  idempotencyKey: "turn",
};
const privateFiles = () => ({
  privateAttachmentRun: { accountId: "owner", verify: vi.fn() },
  attachmentIds: ["file"],
});
const built = {
  body: { account: "owner", engine: { id: "codex", model: "gpt-5" } },
  sources: [],
  permissionMode: "supervised",
  collaborationMode: "act",
  engineId: "codex",
  modelId: "gpt-5",
};

function child(spaceId = "team"): AiInvocationRequest {
  return {
    ...parent,
    trigger: "delegated",
    parentRunId: "parent",
    delegatedFrom: "parent",
    spaceId,
    delegationTarget: {
      owner: "owner",
      parentRunId: "parent",
      spaceId,
      engine: "codex",
      model: "gpt-5",
      mode: { id: "supervised", label: "Supervised", kind: "asks", native: "read-only" },
      verify() {
        host.order.push("verify");
        if (host.account !== "owner") throw new Error("Account changed");
        if (spaceId && !host.spaces.includes(spaceId)) throw new Error("Space revoked");
      },
    },
  };
}

beforeEach(() => {
  vi.resetAllMocks();
  host.account = "owner";
  host.spaces = ["team"];
  host.order = [];
  host.home.mockResolvedValue("other-space");
  host.grants.mockResolvedValue([]);
  host.build.mockResolvedValue(built);
  host.remember.mockImplementation(async () => {
    host.order.push("remember");
  });
  host.artifact.mockResolvedValue(undefined);
  host.invoke.mockImplementation(async () => {
    host.order.push("start");
  });
});

describe("delegated local launches", () => {
  it.each(["team", ""])(
    "keeps the exact parent scope %j through the last ownership check",
    async (spaceId) => {
      const result = await startLocalRun(child(spaceId));
      expect(host.home).not.toHaveBeenCalled();
      expect(host.grants).toHaveBeenCalledWith(undefined, "agent", "run");
      expect(host.build).toHaveBeenCalledWith(expect.objectContaining({ spaceId }), "run", "");
      expect(host.remember).toHaveBeenCalledWith(
        "run",
        "",
        expect.objectContaining({
          spaceId,
          permissionMode: "supervised",
          collaborationMode: "act",
        }),
        [],
        expect.objectContaining({ account: "owner", parentRunId: "parent" }),
      );
      expect(host.order.slice(-3)).toEqual(["remember", "verify", "start"]);
      expect(host.invoke).toHaveBeenCalledExactlyOnceWith("agent_run_start", {
        runId: "run",
        body: built.body,
      });
      expect(result).toMatchObject({ invocationId: "run", conversationId: "", state: "running" });
    },
  );

  it("preserves Personal even for a child without an explicit CLI target", async () => {
    await startLocalRun({ ...child(""), delegationTarget: undefined });
    expect(host.home).not.toHaveBeenCalled();
    expect(host.build).toHaveBeenCalledWith(expect.objectContaining({ spaceId: "" }), "run", "");
  });

  it.each([true, false])(
    "refuses a missing Space before grants even when the target check passes (explicit %s)",
    async (explicit) => {
      const input = child();
      host.spaces = [];
      if (explicit && input.delegationTarget) input.delegationTarget.verify = vi.fn();
      else input.delegationTarget = undefined;
      await expect(startLocalRun(input)).rejects.toThrow(/Space is no longer available/);
      expect(host.home).not.toHaveBeenCalled();
      expect(host.grants).not.toHaveBeenCalled();
      expect(host.invoke).not.toHaveBeenCalled();
    },
  );

  const conflicts: Partial<AiInvocationRequest>[] = [
    { trigger: "message" },
    { delegatedFrom: "other" },
    { parentRunId: "other" },
    { spaceId: "" },
    { spaceId: undefined },
    { hosted: true },
    { originDeviceId: "another-device" },
    privateFiles(),
  ];
  it.each(conflicts)("rejects a target with a conflicting request %o", async (conflict) => {
    await expect(startLocalRun({ ...child(), ...conflict })).rejects.toThrow(
      /parent's local scope/,
    );
    expect(host.grants).not.toHaveBeenCalled();
    expect(host.build).not.toHaveBeenCalled();
    expect(host.remember).not.toHaveBeenCalled();
    expect(host.invoke).not.toHaveBeenCalled();
  });

  it("checks the owner before preparing grants", async () => {
    host.account = "other";
    await expect(startLocalRun(child())).rejects.toThrow("Account changed");
    expect(host.grants).not.toHaveBeenCalled();
    expect(host.invoke).not.toHaveBeenCalled();
  });

  it("checks again before remembering a run if the Space was revoked during preparation", async () => {
    host.build.mockImplementation(async () => {
      host.spaces = [];
      return built;
    });
    await expect(startLocalRun(child())).rejects.toThrow("Space revoked");
    expect(host.remember).not.toHaveBeenCalled();
    expect(host.invoke).not.toHaveBeenCalled();
  });

  it("stops after recording the run if the account changed while saving", async () => {
    host.remember.mockImplementation(async () => {
      host.account = "other";
    });
    await expect(startLocalRun(child())).rejects.toThrow("Account changed");
    expect(host.remember).toHaveBeenCalledOnce();
    expect(host.invoke).not.toHaveBeenCalled();
  });

  it("checks access after the last optional artifact write even if the write failed", async () => {
    host.build.mockResolvedValue({ ...built, requestedKind: "note" });
    host.artifact.mockImplementation(async () => {
      host.spaces = [];
      throw new Error("Artifact unavailable");
    });
    await expect(startLocalRun(child())).rejects.toThrow("Space revoked");
    expect(host.artifact).toHaveBeenCalledOnce();
    expect(host.invoke).not.toHaveBeenCalled();
  });
});

describe("recording the effective CLI for later delegation", () => {
  it("records the locally resolved CLI, model and modes even when request defaults differ", async () => {
    await startLocalRun({
      ...parent,
      engineId: "claude",
      modelId: "sonnet",
      permissionMode: "full-access",
    });
    expect(host.home).toHaveBeenCalledWith("owner", "agent");
    expect(host.remember).toHaveBeenCalledWith(
      "run",
      "conversation",
      expect.objectContaining({
        spaceId: "other-space",
        permissionMode: "supervised",
        collaborationMode: "act",
      }),
      [],
      expect.objectContaining({ account: "owner", engineId: "codex", modelId: "gpt-5" }),
    );
  });

  it.each([{ hosted: true }, { originDeviceId: "another-device" }, privateFiles()])(
    "keeps ineligible parents out of local CLI delegation for %o",
    async (patch) => {
      await startLocalRun({ ...parent, ...patch });
      const ownership = host.remember.mock.calls[0]?.[4];
      expect(ownership).toMatchObject({ account: "owner" });
      expect(ownership).not.toHaveProperty("engineId");
      expect(ownership).not.toHaveProperty("modelId");
    },
  );

  it("never records a requested CLI when the body resolved no engine", async () => {
    host.build.mockResolvedValue({ ...built, engineId: undefined, body: {} });
    await startLocalRun({ ...parent, engineId: "claude", modelId: "sonnet" });
    const ownership = host.remember.mock.calls[0]?.[4];
    expect(ownership).toMatchObject({ account: "owner" });
    expect(ownership).not.toHaveProperty("engineId");
    expect(ownership).not.toHaveProperty("modelId");
  });
});
