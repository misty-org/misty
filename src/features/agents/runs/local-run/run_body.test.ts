import { beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  chats: [] as Record<string, unknown>[],
  agent: undefined as Record<string, unknown> | undefined,
  signedIn: true,
  defaultEngine: "claude" as string | Error,
  folder: undefined as string | undefined,
  projectChat: false,
  modes: [] as unknown[],
  mode: { id: "bypass", kind: "acts" } as { id: string; kind: string } | undefined,
  state: { permissionMode: "", mode: "act" } as Record<string, unknown>,
  receipts: [] as unknown[],
  apps: [] as unknown[],
  personas: "",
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
  effectiveEffort: (input: { chosen: string; agentEffort?: string }) =>
    input.chosen || input.agentEffort || "",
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
vi.mock("@/features/agents/personas/catalog_api", () => ({
  personaInstructions: vi.fn(async () => host.personas),
}));
vi.mock("@/features/computer-use/computer_use_attachment", () => ({
  takeComputerUseAttachment: () => host.computer,
}));
vi.mock("@/features/agents/multirun/multirun_folders", () => ({
  multirunFolderOf: vi.fn(async () => host.folder),
}));
vi.mock("@/features/agents/threads/continuation", () => ({
  continuationNote: vi.fn(async () => "Continued from Ana's thread."),
}));
vi.mock("@/features/agents/shared-folders/chat_folder", () => ({
  chatProjectOf: () => "/projects/web",
  isProjectChat: () => host.projectChat,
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
vi.mock("@/features/agents/conversations/state/use_misty_store", () => ({
  useMistyStore: { getState: () => ({ conversations: host.chats }) },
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
    role: "Writer",
    instructions: " Be brief. ",
    engine: "codex",
    engine_model: "sonnet",
    reasoning_effort: "high",
  };
  host.signedIn = true;
  host.defaultEngine = "claude";
  host.folder = undefined;
  host.projectChat = false;
  host.mode = { id: "bypass", kind: "acts" };
  host.state = { permissionMode: "", mode: "act" };
  host.receipts = [];
  host.apps = [];
  host.personas = "";
  host.invoked = [];
  host.choices = { model: "", effort: "" };
  host.computer = undefined;
  host.browser = undefined;
});

describe("buildRunBody", () => {
  it("sends the agent, its engine, model and effort with the chat's facts", async () => {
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
    expect(permissionMode).toBe("bypass");
    expect(collaborationMode).toBe("act");
    expect(sources).toHaveLength(1);
    expect(body).toMatchObject({
      account: "acct",
      engine_mode: "bypass",
      permission_mode: "default",
      conversation_id: "conv",
      conversation_title: "Launch prep",
      signed_in: true,
      apps_connected: true,
      device_names: { d1: "Studio Mac" },
      agent: {
        name: "Ada",
        role: "Writer",
        instructions: "Be brief.\n\nContinued from Ana's thread.",
      },
      agent_memory: { space_id: "home-space", by: "ana" },
      engine: {
        id: "codex",
        model: "sonnet",
        effort: "high",
        folder: "/projects/web",
        space: "space-1",
        thread: { agent_id: "ada", agent: "Ada", title: "Launch prep" },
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
      thread: undefined,
    });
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

  it("plans in a plan mode and teaches when the chat teaches", async () => {
    host.mode = { id: "plan", kind: "plans" };
    expect((await buildRunBody(input(), "r", "conv")).collaborationMode).toBe("plan");
    host.state = { permissionMode: "auto", mode: "teach" };
    host.mode = undefined;
    const taught = await buildRunBody(input(), "r", "conv");
    expect(taught.collaborationMode).toBe("teach");
    expect(taught.permissionMode).toBe("auto");
  });

  it("works in a multirun's folder with no Space thread", async () => {
    host.folder = "/tmp/multirun";
    const { body } = await buildRunBody(input({ spaceId: "space-1" }), "r", "conv");
    expect(body.engine).toMatchObject({ folder: "/tmp/multirun", thread: undefined });
  });

  it("adds named personas to an agentless run and passes attachments for the computer and browser", async () => {
    host.agent = undefined;
    host.personas = "## Persona: Designer";
    host.computer = { display: 1 };
    host.browser = { tab: "t" };
    const { body } = await buildRunBody(input({ agentId: undefined }), "r", "");
    expect(body.agent).toEqual({ name: "", role: "", instructions: "## Persona: Designer" });
    expect(body.computer_use).toEqual({ display: 1 });
    expect(body.browser).toEqual({ tab: "t" });
    expect(body.conversation_title).toBeNull();
  });
});
