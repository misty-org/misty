import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { useSessionRegistry, type AgentSession } from "@features/agents/sessions";
import { answerDeviceRequests } from "./deviceRequests";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  heard: undefined as ((event: { payload: { id: string } }) => void) | undefined,
  stopped: vi.fn(),
  stopSharing: vi.fn(),
  folder: vi.fn(),
  find: vi.fn(),
  catalog: vi.fn(),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (_event: string, heard: typeof mocks.heard) => {
    mocks.heard = heard;
    return mocks.stopped;
  },
}));
vi.mock("@api/native/invoke", () => ({ invoke: mocks.invoke }));
vi.mock("@features/spaces", () => ({
  useProjectRepositoryStore: { getState: () => ({ byProjectId: {} }) },
}));
vi.mock("./sharedFolders", () => ({ followSharedFolders: () => mocks.stopSharing }));
vi.mock("./catalog", () => ({ getWorkspaceCatalog: () => ({ items: [{ id: "w1", name: "M" }] }) }));
vi.mock("./workspaceFolder", () => ({
  getWorkspaceFolders: () => ({ w1: "/code/misty" }),
  readWorkspaceFolder: mocks.folder,
}));
const models = [
  { id: "sonnet", label: "Sonnet", default: true, efforts: [{ id: "low" }, { id: "high" }] },
  { id: "opus", label: "Opus", default: false, fast: { label: "Fast", tier: "fast" } },
];
vi.mock("@features/agents/engineCatalog", () => ({
  chatCommandList: async () => [],
  engineCatalog: mocks.catalog,
  engineModels: async () => models,
  findFiles: mocks.find,
  listEngines: async () => [{ id: "claude", name: "Claude Code", installed: true }],
}));
vi.mock("@features/agents/composerControls", () => ({
  chatEffort: ({ chosen }: { chosen: string }) => chosen || "high",
  effectivePermissionMode: () => "",
  engineModesFor: async () => [
    { id: "supervised", label: "Supervised", kind: "asks" },
    { id: "plan", label: "Plan", kind: "plans" },
  ],
  useCollaborationStore: {
    getState: () => ({ load: async () => undefined, byConversation: {}, modeFor: () => "plan" }),
  },
  useComposerChoices: {
    getState: () => ({ load: async () => undefined, byConversation: { s1: { model: "sonnet" } } }),
  },
}));

let stop = () => {};
/** What the window answers when another device asks for this. */
async function ask(op: string, args: object = {}) {
  mocks.invoke.mockImplementation(async (command: string) => {
    if (command === "host_request_take") return { op, args };
    if (command === "engine_settings_get") return { claudeFastMode: null, theme: "kept" };
  });
  mocks.heard!({ payload: { id: "r1" } });
  await vi.waitFor(() =>
    expect(mocks.invoke).toHaveBeenCalledWith("host_request_answer", expect.anything()),
  );
  const [, said] = mocks.invoke.mock.calls.find(([command]) => command === "host_request_answer")!;
  return said.problem ?? said.answer;
}

// The first request loads the answers, which can take longer than a test waits for one.
beforeAll(() => import("./deviceAnswers"), 30_000);

beforeEach(async () => {
  mocks.folder.mockResolvedValue({ path: "/code/misty", git: null });
  useSessionRegistry.setState({ account: "me", sessionsById: {}, hydrated: true });
  useSessionRegistry
    .getState()
    .upsertSession({ sessionId: "s1", account: "me", workspaceId: "w1" } as AgentSession);
  mocks.invoke.mockResolvedValue(undefined);
  stop = answerDeviceRequests({ account: "me", scope: "scope" });
  await vi.waitFor(() => expect(mocks.heard).toBeTruthy());
});
afterEach(() => {
  stop();
  vi.resetAllMocks();
});

it("says what a conversation's agent offers and what it uses now", async () => {
  expect(await ask("agents.options", { engine: "claude", conversation: "s1" })).toEqual({
    models,
    modes: expect.any(Array),
    speed: { claudeFastMode: null, codexServiceTier: undefined },
    chosen: { model: "sonnet", effort: "high", mode: "plan" },
  });
});

it("says only where a file is inside its workspace", async () => {
  mocks.find.mockResolvedValue([
    { path: "/code/misty/src/app.ts", relative: "src/app.ts", isDir: false },
  ]);
  expect(await ask("workspace.files.find", { workspace: "w1", query: "app" })).toEqual({
    files: [{ path: "src/app.ts", isDir: false }],
  });
  expect(mocks.find).toHaveBeenCalledWith("/code/misty", "app");
});

it("changes an agent's speed and nothing else", async () => {
  await ask("agents.speed", { engine: "claude", tier: "fast", fast: true });
  expect(mocks.invoke).toHaveBeenCalledWith("engine_settings_set", {
    settings: { claudeFastMode: true, theme: "kept" },
  });
});

it("says why it can't answer", async () => {
  expect(await ask("agents.commands", { engine: "claude", workspace: "gone" })).toBe(
    "That computer doesn't have this workspace anymore.",
  );
  mocks.invoke.mockClear();
  expect(await ask("agents.speed", { engine: "claude", tier: "slow", fast: true })).toBe(
    "That agent has no faster speed on this computer.",
  );
  mocks.invoke.mockClear();
  expect(await ask("toString")).toBe("Update Misty on that computer to do this.");
});

it("leaves a request that another window took", async () => {
  mocks.invoke.mockResolvedValue(null);
  mocks.heard!({ payload: { id: "r1" } });
  await Promise.resolve();
  await Promise.resolve();
  expect(mocks.invoke.mock.calls.map(([command]) => command)).toEqual(["host_request_take"]);
});
