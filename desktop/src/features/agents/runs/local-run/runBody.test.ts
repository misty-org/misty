import { beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  signedIn: true,
  defaultEngine: "claude" as string | Error,
  modes: [] as unknown[],
  mode: { id: "bypass", kind: "acts" } as { id: string; kind: string; native?: string } | undefined,
  state: { permissionMode: "", mode: "act" } as Record<string, unknown>,
  apps: [] as unknown[],
  invoked: [] as [string, unknown][],
  choices: { model: "", effort: "" },
}));

vi.mock("@app/windows", () => ({ currentProfile: () => ({ timezone: "UTC" }) }));
vi.mock("@features/agents/engines/enginesApi", () => ({
  engineModels: vi.fn(async () => [{ id: "opus", default: true }, { id: "sonnet" }]),
}));
vi.mock("@features/agents/conversations/composer/controls/engineOptions", () => ({
  chatEffort: (input: { chosen: string }) => input.chosen || "",
}));
vi.mock("@features/agents/engines/engineRun", () => ({
  defaultEngineId: vi.fn(async () => {
    if (host.defaultEngine instanceof Error) throw host.defaultEngine;
    return host.defaultEngine;
  }),
}));
vi.mock("@features/agents/engines/engineModes", () => ({
  engineModesFor: vi.fn(async () => host.modes),
}));
vi.mock("@misty/agent-kit/engines/engineModes", () => ({ resolveEngineMode: () => host.mode }));
vi.mock("@features/agents/plans/permissionMode", () => ({ DEFAULT_PERMISSION_MODE: "default" }));
vi.mock("@features/agents/personal/agentAccount", () => ({
  agentAccountId: () => "acct",
  isSignedIn: () => host.signedIn,
}));
vi.mock("@features/agents/localRun", () => ({
  blankConversationState: () => ({ permissionMode: "", mode: undefined }),
  collaborationOf: () => ({ mode: "act" }),
  readConversationState: vi.fn(async () => host.state),
}));
vi.mock("@api/native/invoke", () => ({
  invoke: vi.fn(async (command: string, args: unknown) => {
    host.invoked.push([command, args]);
    if (command === "direct_apps_list") return host.apps;
    return undefined;
  }),
}));
vi.mock("@features/agents/conversations/composer/localAttachments", () => ({
  localAttachmentsForRun: vi.fn(async () => [{ name: "notes.txt" }]),
}));
vi.mock("@features/agents/conversations/composer/controls/composerChoices", async (original) => ({
  ...(await original<object>()),
  choicesForTurn: vi.fn(async () => host.choices),
}));

import { buildRunBody } from "./runBody";

const input = (patch: Record<string, unknown> = {}) =>
  ({
    mode: "chat",
    surfaceId: "global",
    trigger: "message",
    prompt: "Summarize the plan",
    agentId: "ada",
    ...patch,
  }) as never;

beforeEach(() => {
  host.signedIn = true;
  host.defaultEngine = "claude";
  host.mode = { id: "full-access", native: "bypass", kind: "no_asking" };
  host.state = { permissionMode: "", mode: "act" };
  host.apps = [];
  host.invoked = [];
  host.choices = { model: "sonnet", effort: "high" };
});

describe("buildRunBody", () => {
  it.each(["opus", undefined])(
    "launches a fresh child on the verified CLI with model %s",
    async (model) => {
      const result = await buildRunBody(
        input({
          trigger: "delegated",
          parentRunId: "parent",
          delegatedFrom: "parent",
          spaceId: "space-1",
          delegationTarget: {
            parentRunId: "parent",
            owner: "acct",
            spaceId: "space-1",
            engine: "claude",
            model,
            mode: { id: "plan", native: "claude-plan", kind: "plans", label: "Plan" },
            verify: vi.fn(),
          },
        }),
        "child",
        "",
      );
      expect(result).toMatchObject({
        engineId: "claude",
        modelId: model ?? "",
        permissionMode: "plan",
        collaborationMode: "plan",
        body: {
          account: "acct",
          parent_run_id: "parent",
          engine_mode: "claude-plan",
          permission_mode: "plan",
          collaboration_mode: "plan",
          engine: { id: "claude", fresh: true, model: model ?? "", effort: "", space: "space-1" },
        },
      });
      expect(result.body.browser).toBeUndefined();
      expect(result.body.buddy).toBeUndefined();
      expect(JSON.stringify(result.body)).not.toContain("delegationTarget");
    },
  );

  it("sends the run's folder, attachments and mode", async () => {
    host.apps = [{ id: "app" }];
    const { body, permissionMode, collaborationMode } = await buildRunBody(
      input({
        engineId: "codex",
        spaceId: "space-1",
        workspaceFolder: "/work",
        images: [{ mimeType: "image/png", dataUrl: "data:x" }],
      }),
      "run-1",
      "conv",
    );
    expect(permissionMode).toBe("full-access");
    expect(collaborationMode).toBe("act");
    expect(body).toMatchObject({
      account: "acct",
      workspace_folder: "/work",
      engine_mode: "bypass",
      permission_mode: "full-access",
      conversation_id: "conv",
      signed_in: true,
      apps_connected: true,
      engine: { id: "codex", model: "sonnet", effort: "high", space: "space-1" },
      attachments: [
        { name: "notes.txt" },
        { name: "image-1", mime_type: "image/png", data_url: "data:x" },
      ],
    });
  });

  it("gives Buddy's chats Full access, whatever mode was saved", async () => {
    const full = { id: "full-access", native: "bypass", kind: "no_asking" };
    host.modes = [{ id: "supervised", native: "ask", kind: "asks" }, full] as never;
    host.mode = { id: "supervised", native: "ask", kind: "asks" };
    host.state = { permissionMode: "supervised", mode: "plan" };
    const { body } = await buildRunBody(input({ buddyChat: true }), "run-1", "conv");
    expect(body).toMatchObject({ permission_mode: "full-access", collaboration_mode: "act" });
    const other = await buildRunBody(input(), "run-1", "conv");
    expect(other.permissionMode).toBe("supervised");
    host.modes = [] as never;
  });

  it("runs on the default engine when none is named, and takes the person's model choice", async () => {
    host.choices = { model: "opus", effort: "low" };
    const { body } = await buildRunBody(input(), "run-1", "conv");
    expect(body.engine).toMatchObject({
      id: "claude",
      model: "opus",
      effort: "low",
    });
    expect(body.engine).not.toHaveProperty("thread");
  });

  it("leaves the engine out when there is none to run on", async () => {
    host.defaultEngine = new Error("none");
    const { body } = await buildRunBody(input({ agentId: undefined }), "run-1", "conv");
    expect(body.engine).toBeUndefined();
  });

  it("plans in a plan mode", async () => {
    host.mode = { id: "plan", kind: "plans" };
    expect((await buildRunBody(input(), "r", "conv")).collaborationMode).toBe("plan");
  });

  it("offers the browser without enabling Buddy", async () => {
    const { body } = await buildRunBody(input({ agentId: undefined }), "r", "");
    expect(body.buddy).toBeUndefined();
    expect(body.browser).toBe(true);
  });
});

describe("Gemini CLI request", () => {
  beforeEach(() => {
    host.defaultEngine = "gemini";
    host.mode = { id: "supervised", kind: "asks", native: "default" };
  });
  it("never sends a stale conversation model or effort to Gemini", async () => {
    const result = await buildRunBody(
      input({ modelId: "sonnet", reasoningEffort: "high" }),
      "run",
      "conv",
    );
    expect(result).toMatchObject({
      engineId: "gemini",
      permissionMode: "supervised",
      modelId: "",
      body: { engine: { id: "gemini", model: "", effort: "" }, engine_mode: "default" },
    });
    expect(result.body.model_id).toBeUndefined();
    expect(result.body.reasoning_effort).toBeUndefined();
  });
  it.each([{ collaborationMode: "plan" }, { permissionMode: "plan" }])(
    "refuses unsupported scope or permissions %o",
    async (patch) => {
      await expect(buildRunBody(input(patch), "run", "conv")).rejects.toThrow(/supervised/);
    },
  );
  it("fails closed when native supervised mode is absent", async () => {
    host.mode = undefined;
    await expect(buildRunBody(input(), "run", "conv")).rejects.toThrow(/supervised/);
  });
});
