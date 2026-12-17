import { beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  chats: [] as Record<string, unknown>[],
  agent: undefined as Record<string, unknown> | undefined,
  signedIn: true,
  defaultEngine: "claude" as string | Error,
  modes: [] as unknown[],
  mode: { id: "bypass", kind: "acts" } as { id: string; kind: string; native?: string } | undefined,
  state: { permissionMode: "", mode: "act" } as Record<string, unknown>,
  receipts: [] as unknown[],
  apps: [] as unknown[],
  invoked: [] as [string, unknown][],
  choices: { model: "", effort: "" },
  computer: undefined as unknown,
  browser: undefined as unknown,
  hub: { agent_id: "ada", skills: ["docs"] } as { agent_id: string; skills: string[] },
}));

vi.mock("@/features/agents/spaces-gateway/spaces_gateway", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  spacesGateway: { get: () => ({ spaceRequest: vi.fn(async () => host.hub) }) },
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
vi.mock("@/features/agents/personal/personal_agents_store", () => ({
  personalAgentFor: vi.fn(async () => host.agent),
}));
vi.mock("@/features/agents/personal/agent_home_space", () => ({ homeSpaceOf: () => "home-space" }));
vi.mock("@/features/account/core", () => ({
  useUserStore: { getState: () => ({ me: { username: " ana " } }) },
}));
vi.mock("@/native/invoke", () => ({
  invoke: vi.fn(async (command: string, args: unknown) => {
    host.invoked.push([command, args]);
    if (command === "agent_run_receipts") return host.receipts;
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
vi.mock("@/features/agents/now/teammates", () => ({ teammateClaimsNote: () => "" }));
vi.mock("@/features/agents/personal/project_names", () => ({
  projectNames: { maybe: () => async () => "Launch" },
}));
vi.mock("@/features/agents/conversations/state/use_misty_store", () => ({
  useMistyStore: { getState: () => ({ conversations: host.chats }) },
}));

import { buildRunBody } from "./run_body";
import { toServerInvocation } from "@/features/agents/runs/invocations/server_invocation";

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
  host.chats = [
    {
      id: "conv",
      title: "Launch prep",
      messages: [
        { role: "user", content: "Summarize the plan" },
        { role: "assistant", content: "", invocationId: "older" },
        { role: "assistant", content: "", invocationId: "run-1" },
        { role: "assistant", content: "", invocationId: "old2" },
      ],
    },
  ];
  host.agent = {
    name: "Ada",
    project_id: "proj-1",
    role: "Writer",
    instructions: " Be brief. ",
    engine: "codex",
  };
  host.signedIn = true;
  host.defaultEngine = "claude";
  host.mode = { id: "full-access", native: "bypass", kind: "no_asking" };
  host.state = { permissionMode: "", mode: "act" };
  host.receipts = [];
  host.apps = [];
  host.invoked = [];
  host.choices = { model: "sonnet", effort: "high" };
  host.computer = undefined;
  host.browser = undefined;
});

describe("buildRunBody", () => {
  it("passes the exact prompt ID only to its direct local thread launch", async () => {
    const turn = {
      mode: "drawer",
      executionMode: "user",
      channelId: "channel",
      conversationId: "conv",
      spaceId: "space-1",
      windowLabel: "main",
      originDeviceId: "device_here",
      threadPromptId: "agent_message_9",
    };
    expect(toServerInvocation(input(turn))).not.toHaveProperty("thread_prompt_id");
    expect((await buildRunBody(input(turn), "run", "conv")).body).toMatchObject({
      thread_prompt_id: "agent_message_9",
      origin_device_id: "device_here",
      conversation_id: "conv",
      engine: { space: "space-1", channel: "channel" },
    });
    for (const patch of [
      { hosted: true },
      { originDeviceId: undefined },
      { channelId: undefined },
      { taskId: "task" },
      { parentRunId: "parent" },
      { conversationId: "another" },
      { trigger: "delegated" },
      { threadPromptId: undefined },
    ]) {
      const { body } = await buildRunBody(input({ ...turn, ...patch }), "run", "conv");
      expect(body).not.toHaveProperty("thread_prompt_id");
    }
  });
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
      expect(result.body.agent_memory).toBeUndefined();
      expect(result.body.browser).toBeUndefined();
      expect(result.body.computer_use).toBeUndefined();
      expect(JSON.stringify(result.body)).not.toContain("delegationTarget");
    },
  );

  it("sends the agent, its engine, and the asker's model and effort with the chat's facts", async () => {
    host.receipts = [{ path: "a.md" }];
    host.apps = [{ id: "app" }];
    const { body, sources, permissionMode, collaborationMode } = await buildRunBody(
      input({
        spaceId: "space-1",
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
      engine_mode: "bypass",
      permission_mode: "full-access",
      conversation_id: "conv",
      conversation_title: "Launch prep",
      signed_in: true,
      apps_connected: true,
      device_names: { d1: "Studio Mac" },
      agent: {
        name: "Ada",
        role: "Writer",
        instructions: "Be brief.",
      },
      agent_memory: { space_id: "home-space", project_id: "proj-1", by: "ana" },
      engine: {
        id: "codex",
        model: "sonnet",
        effort: "high",
        space: "space-1",
      },
      resolved_context: [{ kind: "note", title: "Plan", content: "Ship it" }],
      prior_write_receipts: JSON.stringify([{ path: "a.md" }]),
      attachments: [
        { name: "notes.txt" },
        { name: "image-1", mime_type: "image/png", data_url: "data:x" },
      ],
    });
    expect(host.invoked.find(([command]) => command === "agent_run_receipts")![1]).toEqual({
      runIds: ["old2", "older"],
    });
  });

  it("runs on the default engine for an agent on Misty, and takes the person's model choice", async () => {
    host.agent = { ...host.agent, engine: "misty" };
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
    host.agent = undefined;
    host.defaultEngine = new Error("none");
    const { body } = await buildRunBody(input({ agentId: undefined }), "run-1", "conv");
    expect(body.engine).toBeUndefined();
    expect(body.agent).toBeUndefined();
    expect(body.agent_memory).toBeUndefined();
    expect(body.prior_write_receipts).toBe("");
  });

  it("names a chat only by a title the person gave it", async () => {
    host.chats[0]!.title = "Summarize the plan";
    expect((await buildRunBody(input(), "run-1", "conv")).body.conversation_title).toBeNull();
    host.chats[0]!.title = "New conversation";
    expect((await buildRunBody(input(), "run-1", "conv")).body.conversation_title).toBeNull();
  });

  it("plans in a plan mode", async () => {
    host.mode = { id: "plan", kind: "plans" };
    expect((await buildRunBody(input(), "r", "conv")).collaborationMode).toBe("plan");
  });

  it("passes attachments for the computer and browser on an agentless run", async () => {
    host.agent = undefined;
    host.computer = { display: 1 };
    host.browser = { tab: "t" };
    const { body } = await buildRunBody(input({ agentId: undefined }), "r", "");
    expect(body.agent).toBeUndefined();
    expect(body.computer_use).toEqual({ display: 1 });
    expect(body.browser).toEqual({ tab: "t" });
    expect(body.conversation_title).toBeNull();
  });

  it("marks Hub's runs with the skills it has on, and a teammate's run as hosted", async () => {
    host.agent = { ...host.agent, id: "ada", origin: "orchestrator" };
    const { body } = await buildRunBody(input({ spaceId: "space-1", hosted: true }), "r", "conv");
    expect(body.hub).toEqual({ skills: ["docs"] });
    expect(body.hosted).toBe(true);
    expect(body.agent_kit).toBeUndefined();

    host.hub = { agent_id: "someone-else", skills: [] };
    expect(
      (await buildRunBody(input({ spaceId: "space-1" }), "r", "conv")).body.hub,
    ).toBeUndefined();
  });
});

describe("Gemini CLI request", () => {
  beforeEach(() => {
    host.agent = { ...host.agent, engine: "gemini" };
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
    { hosted: true },
    { privateScratchRun: { verify: vi.fn() } },
  ])("refuses unsupported scope or permissions %o", async (patch) => {
    await expect(buildRunBody(input(patch), "run", "conv")).rejects.toThrow(/supervised/);
  });
  it("fails closed when native supervised mode is absent", async () => {
    host.mode = undefined;
    await expect(buildRunBody(input(), "run", "conv")).rejects.toThrow(/supervised/);
  });
});
