import { beforeEach, describe, expect, it, vi } from "vitest";
import { assertDelegationScope, resolveDelegationTarget } from "./delegationTarget";

const device = vi.hoisted(() => ({
  account: "owner",
  spaces: ["one"],
  list: vi.fn(),
  models: vi.fn(),
  invoke: vi.fn(),
}));
vi.mock("@features/agents/engines/enginesApi", () => ({
  listEngines: device.list,
  listEngineModels: device.models,
}));
vi.mock("@features/agents/personal/agentAccount", () => ({
  agentAccountId: () => device.account,
}));
vi.mock("@app/windows", () => ({
  spacesSnapshot: () => ({ spaces: device.spaces.map((id) => ({ id })) }),
}));
vi.mock("@features/agents/engine-config/channels", () => ({
  OFFERED_ENGINES: ["claude", "codex", "grok", "agy", "gemini"],
}));
vi.mock("@api/native/invoke", () => ({ invoke: device.invoke }));

const parent = {
  runId: "parent",
  spaceId: "one",
  account: "owner",
  engineId: "claude",
  modelId: "sonnet",
  permissionMode: "supervised",
  collaborationMode: "act",
};
const cli = (id: string) => ({
  id,
  installed: true,
  supportsMcp: true,
  modes: [
    { id: id === "claude" ? "bypassPermissions" : "full-access", kind: "no_asking" },
    { id: id === "claude" ? "default" : "read-only", kind: "asks" },
    { id: id === "claude" ? "acceptEdits" : "default", kind: "edits" },
    { id: "plan", kind: "plans" },
  ],
});
const resolve = resolveDelegationTarget;
const codex = { engine: "codex" };
const rejected = { code: "invalid_request" };

beforeEach(() => {
  vi.resetAllMocks();
  device.account = "owner";
  device.spaces = ["one"];
  device.list.mockResolvedValue([cli("claude"), cli("codex")]);
  device.invoke.mockResolvedValue([
    { engine: "claude", enabled: true },
    { engine: "codex", enabled: true },
  ]);
  device.models.mockImplementation(async (engine: string) =>
    engine === "claude"
      ? [{ id: "sonnet" }, { id: "opus" }]
      : [{ id: "gpt-5" }, { id: "vendor/model:one" }],
  );
});

describe("local CLI delegation", () => {
  it("keeps the same CLI's model, and the selected CLI's native permissions", async () => {
    const same = await resolve(parent, { engine: "claude" });
    const other = await resolve(parent, codex);
    expect(same).toMatchObject({ model: "sonnet", mode: { native: "default" } });
    expect(other).toEqual({
      engine: "codex",
      mode: { id: "supervised", label: "Supervised", kind: "asks", native: "read-only" },
      spaceId: "one",
      owner: "owner",
      parentRunId: "parent",
    });
    expect(device.invoke).toHaveBeenCalledWith("engine_channels_list");
    expect(device.models).not.toHaveBeenCalled();
  });

  it.each([
    [{ model: "opus" }, { engine: "claude", model: "opus" }],
    [
      { ...codex, model: "vendor/model:one" },
      { engine: "codex", model: "vendor/model:one" },
    ],
  ])("resolves the model of %o on its CLI", async (task, expected) => {
    expect(await resolve(parent, task)).toMatchObject(expected);
  });

  it.each([
    { permissionMode: "plan" },
    { collaborationMode: "plan", permissionMode: "full-access" },
  ])("preserves planning with %o", async (overrides) => {
    const target = await resolve({ ...parent, ...overrides }, codex);
    expect(target.mode).toMatchObject({ kind: "plans", native: "plan" });
  });

  it("maps accept-edits to the correct native mode even where default has a different meaning", async () => {
    const edits = { ...parent, permissionMode: "accept-edits" };
    expect((await resolve(edits, { engine: "claude" })).mode.native).toBe("acceptEdits");
    expect((await resolve(edits, codex)).mode.native).toBe("default");
  });

  it.each([
    { account: "someone-else" },
    { spaceId: "left-space" },
    { runId: "" },
    { engineId: undefined },
    { engineId: "misty" },
    { permissionMode: "unknown" },
    { permissionMode: "default" },
    { collaborationMode: "other" },
  ])("requires a verified local parent for %o before discovery", async (overrides) => {
    await expect(resolve({ ...parent, ...overrides }, codex)).rejects.toMatchObject(rejected);
    expect(device.list).not.toHaveBeenCalled();
  });

  it.each([
    { installed: false },
    { supportsMcp: undefined },
    { supportsMcp: false },
    { modes: [{ kind: "no_asking", id: "bypass" }] },
    { modes: [{ kind: "asks", id: "" }] },
  ])("rejects an incompatible CLI with %o", async (overrides) => {
    device.list.mockResolvedValue([{ ...cli("codex"), ...overrides }]);
    await expect(resolve(parent, codex)).rejects.toMatchObject(rejected);
  });

  it("rejects a hidden CLI even when installed and enabled", async () => {
    device.list.mockResolvedValue([cli("hidden")]);
    device.invoke.mockResolvedValue([{ engine: "hidden", enabled: true }]);
    await expect(resolve(parent, { engine: "hidden" })).rejects.toMatchObject(rejected);
  });

  it("rejects a disabled CLI and never degrades planning to action", async () => {
    device.invoke.mockResolvedValueOnce([{ engine: "codex", enabled: false }]);
    await expect(resolve(parent, codex)).rejects.toMatchObject(rejected);
    device.list.mockResolvedValue([{ ...cli("codex"), modes: cli("codex").modes.slice(0, 3) }]);
    await expect(resolve({ ...parent, collaborationMode: "plan" }, codex)).rejects.toMatchObject(
      rejected,
    );
  });

  it.each([
    { engine: "" },
    { model: "" },
    { model: "gpt-5" },
    { ...codex, model: "GPT-5" },
    { ...codex, model: "sonnet" },
  ])("rejects an invalid explicit choice %o", async (task) => {
    await expect(resolve(parent, task)).rejects.toMatchObject(rejected);
  });

  it("rejects CLI flags even if listed in custom models", async () => {
    device.models.mockResolvedValue([{ id: "--flag" }]);
    await expect(resolve(parent, { model: "--flag" })).rejects.toMatchObject(rejected);
  });

  it("fails closed if model discovery fails and keeps native error details local", async () => {
    device.models.mockRejectedValue(new Error("private path"));
    await expect(resolve(parent, { model: "opus" })).rejects.toMatchObject({
      ...rejected,
      message: expect.not.stringContaining("private path"),
    });
  });

  it("rejects membership loss during discovery before requesting models", async () => {
    device.invoke.mockImplementation(async () => {
      device.spaces = [];
      return [{ engine: "codex", enabled: true }];
    });
    await expect(resolve(parent, { ...codex, model: "gpt-5" })).rejects.toMatchObject(rejected);
    expect(device.models).not.toHaveBeenCalled();
  });

  it("rejects an account switch while checking a model", async () => {
    device.models.mockImplementation(async () => {
      device.account = "other";
      return [{ id: "opus" }];
    });
    await expect(resolve(parent, { model: "opus" })).rejects.toMatchObject(rejected);
  });

  it("rechecks scope at launch and only allows an explicitly Personal parent outside Spaces", async () => {
    const space = await resolve(parent, codex);
    const personal = await resolve({ ...parent, spaceId: "" }, codex);
    device.spaces = [];
    expect(() => assertDelegationScope(space)).toThrow(/Space/);
    expect(() => assertDelegationScope(personal)).not.toThrow();
    device.account = "other";
    expect(() => assertDelegationScope(personal)).toThrow(/account/);
  });
});

describe("explicit local worker placement", () => {
  const worktrees = { supportsWorkerWorktrees: true, supportsTopLevelWorkerWorktrees: true };
  const host = { ...worktrees, supportsWorkerRepositorySelection: true };
  const choice = {
    worktree: "new-top-level" as const,
    baseBranch: "release/v2",
    repo: "github.com/owner/repo",
  };
  it.each(["claude", "codex"])(
    "preserves exact placement only on a capable supervised %s host",
    async (engine) => {
      const task = { engine, ...choice };
      device.list.mockResolvedValueOnce([{ ...cli(engine), ...worktrees }]);
      await expect(resolve(parent, task)).rejects.toMatchObject(rejected);
      device.list.mockResolvedValue([{ ...cli(engine), ...host }]);
      await expect(resolve(parent, task)).resolves.toMatchObject({
        ...task,
        mode: { kind: "asks" },
      });
      for (const permissionMode of ["full-access", "plan", "accept-edits"])
        await expect(resolve({ ...parent, permissionMode }, task)).rejects.toMatchObject(rejected);
    },
  );
  it("does not allow a third CLI to self-declare repository selection support", async () => {
    device.list.mockResolvedValue([{ ...cli("grok"), ...host }]);
    device.invoke.mockResolvedValue([{ engine: "grok", enabled: true }]);
    await expect(resolve(parent, { engine: "grok", ...choice })).rejects.toMatchObject(rejected);
  });
  it("rejects nested repository choices before device discovery", async () => {
    await expect(
      resolve({ ...parent, parentRunId: "other" }, { ...codex, ...choice }),
    ).rejects.toMatchObject(rejected);
    expect(device.list).not.toHaveBeenCalled();
  });
});

describe("supervised Gemini CLI delegation", () => {
  const target = { engine: "gemini" };
  const engine = {
    ...cli("gemini"),
    version: "0.68.0",
    modes: [{ id: "default", kind: "asks" }],
  };
  const channel = { ...target, enabled: true, current: null, channels: [] };
  beforeEach(() => {
    device.list.mockResolvedValue([engine]);
    device.invoke.mockResolvedValue([channel]);
  });
  it("uses only the supervised session default even for a parent with a previous model", async () => {
    for (const entry of [parent, { ...parent, engineId: "gemini" }]) {
      const child = await resolve(entry, target);
      expect(child).toMatchObject({
        ...target,
        mode: { id: "supervised", kind: "asks", native: "default" },
        owner: parent.account,
        spaceId: parent.spaceId,
        parentRunId: parent.runId,
      });
      expect(child).not.toHaveProperty("model");
      expect(child).not.toHaveProperty("effort");
    }
    expect(device.models).not.toHaveBeenCalled();
  });
  it.each([
    { model: "default" },
    { model: "gemini" },
    { effort: "high" },
    { worktree: "new-child" as const },
  ])("rejects explicit overrides %o without model discovery", async (opts) => {
    device.list.mockResolvedValue([{ ...engine, supportsWorkerWorktrees: true }]);
    await expect(resolve(parent, { ...target, ...opts })).rejects.toMatchObject(rejected);
    expect(device.models).not.toHaveBeenCalled();
  });
  it.each([
    { version: "0.67.0" },
    { version: null },
    { modes: [{ id: "override", kind: "asks" }] },
  ])("refuses an incompatible adapter %o", async (patch) => {
    device.list.mockResolvedValue([{ ...engine, ...patch }]);
    await expect(resolve(parent, target)).rejects.toMatchObject(rejected);
  });
  it.each([{ current: "relay" }, { channels: [{}] }, { enabled: false }])(
    "refuses mixed or disabled channels %o",
    async (patch) => {
      device.invoke.mockResolvedValue([{ ...channel, ...patch }]);
      await expect(resolve(parent, target)).rejects.toMatchObject(rejected);
    },
  );
  it.each(["plan", "full-access", "accept-edits"])(
    "never reinterprets %s as supervised",
    async (permissionMode) => {
      await expect(resolve({ ...parent, permissionMode }, target)).rejects.toMatchObject(rejected);
    },
  );
});
