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
  computer: undefined as unknown,
  browser: undefined as unknown,
}));

vi.mock("@/features/app-windows", () => ({ currentProfile: () => ({ timezone: "UTC" }) }));
vi.mock("@/features/agents/engines/engines_api", () => ({
  mistyEngine: "misty",
  engineModels: vi.fn(async () => [{ id: "opus" }, { id: "sonnet" }]),
  usablePick: (_engine: string, models: { id: string }[], wanted: string) =>
    models.some((m) => m.id === wanted) ? wanted : models[0]!.id,
  modelNamed: (models: { id: string }[], id: string) => models.find((m) => m.id === id),
}));
vi.mock("@/features/agents/conversations/composer/controls/engine_options", () => ({
  effectiveEffort: (input: { chosen: string }) => input.chosen || "",
}));
vi.mock("@/features/agents/engines/engine_run", () => ({
  defaultEngineId: vi.fn(async () => {
    if (host.defaultEngine instanceof Error) throw host.defaultEngine;
    return host.defaultEngine;
  }),
}));
vi.mock("@/features/agents/engines/engine_modes", () => ({
  engineModesFor: vi.fn(async () => host.modes),
  resolveEngineMode: () => host.mode,
}));
vi.mock("@/features/agents/plans/permission_mode", () => ({ DEFAULT_PERMISSION_MODE: "default" }));
vi.mock("@/features/computer-use/computer_use_attachment", () => ({
  takeComputerUseAttachment: () => host.computer,
}));
vi.mock("@/features/agents/personal/agent_account", () => ({
  agentAccountId: () => "acct",
  isSignedIn: () => host.signedIn,
}));
vi.mock("@/features/agents/local_run", () => ({
  blankConversationState: () => ({ permissionMode: "", mode: undefined }),
  collaborationOf: () => ({ mode: "act" }),
  readConversationState: vi.fn(async () => host.state),
  computerName: vi.fn(async () => "Studio Mac"),
}));
vi.mock("@/native/invoke", () => ({
  invoke: vi.fn(async (command: string, args: unknown) => {
    host.invoked.push([command, args]);
    if (command === "direct_apps_list") return host.apps;
    return undefined;
  }),
}));
vi.mock("@/features/agents/conversations/composer/local_attachments", () => ({
  localAttachmentsForRun: vi.fn(async () => [{ name: "notes.txt" }]),
}));
vi.mock("@/features/agents/conversations/composer/controls/composer_choices", () => ({
  choicesForTurn: vi.fn(async () => host.choices),
  takeBrowserAttachment: () => host.browser,
}));
vi.mock("./resolved_context", () => ({
  resolveContext: vi.fn(async () => [
    { kind: "note", title: "Plan", content: "Ship it", citation: { id: "n" } },
  ]),
}));

import { buildRunBody } from "./run_body";

const input = (patch: Record<string, unknown> = {}) =>
  ({
    mode: "chat",
    surfaceId: "global",
    trigger: "message",
    prompt: "Summarize the plan",
    context: [],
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
  host.computer = undefined;
  host.browser = undefined;
});

describe("buildRunBody", () => {
  it.each(["opus", undefined])(
    "launches a fresh child on the verified CLI with model %s",
    async (model) => {
      host.browser = { tabId: "parent-browser" };
      host.computer = { enabled: true };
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
      expect(result.body.computer_use).toBeUndefined();
      expect(JSON.stringify(result.body)).not.toContain("delegationTarget");
    },
  );

  it("sends the run's folder, sources, attachments and mode", async () => {
    host.apps = [{ id: "app" }];
    const { body, sources, permissionMode, collaborationMode } = await buildRunBody(
      input({
        engineId: "codex",
        spaceId: "space-1",
        workspaceFolder: "/work",
        deviceContexts: [{ deviceId: "d1" }],
        images: [{ mimeType: "image/png", dataUrl: "data:x" }],
      }),
      "run-1",
      "conv",
    );
    expect(permissionMode).toBe("full-access");
    expect(collaborationMode).toBe("act");
    expect(sources).toHaveLength(1);
    expect(body).toMatchObject({
      account: "acct",
      workspace_folder: "/work",
      engine_mode: "bypass",
      permission_mode: "full-access",
      conversation_id: "conv",
      signed_in: true,
      apps_connected: true,
      device_names: { d1: "Studio Mac" },
      engine: { id: "codex", model: "sonnet", effort: "high", space: "space-1" },
      resolved_context: [{ kind: "note", title: "Plan", content: "Ship it" }],
      attachments: [
        { name: "notes.txt" },
        { name: "image-1", mime_type: "image/png", data_url: "data:x" },
      ],
    });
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

  it("passes attachments for the computer and browser on a run", async () => {
    host.computer = { display: 1 };
    host.browser = { tab: "t" };
    const { body } = await buildRunBody(input({ agentId: undefined }), "r", "");
    expect(body.computer_use).toEqual({ display: 1 });
    expect(body.browser).toEqual({ tab: "t" });
  });
});

describe("Gemini CLI request", () => {
  beforeEach(() => {
    host.defaultEngine = "gemini";
    host.mode = { id: "supervised", kind: "asks", native: "default" };
  });
  it("never sends a stale conversation model, effort or thinking preference to Gemini", async () => {
    const result = await buildRunBody(
      input({ modelId: "sonnet", reasoningEffort: "high", thinkingMode: "deep" }),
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
    expect(result.body.thinking_mode).toBeUndefined();
  });
  it.each([
    { collaborationMode: "plan" },
    { permissionMode: "plan" },
  ])("refuses unsupported scope or permissions %o", async (patch) => {
    await expect(buildRunBody(input(patch), "run", "conv")).rejects.toThrow(/supervised/);
  });
  it("fails closed when native supervised mode is absent", async () => {
    host.mode = undefined;
    await expect(buildRunBody(input(), "run", "conv")).rejects.toThrow(/supervised/);
  });
});
