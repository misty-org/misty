import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useSessionRegistry, type AgentSession } from "@features/agents/sessions";
import { followQueuedMessages } from "./queuedRuns";
import { useWorkspaceStructuredSessionStore } from "./workspaceStructuredSessionStore";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  list: vi.fn(),
  conversations: vi.fn(),
  events: vi.fn(),
  runPrompt: vi.fn(),
  choose: vi.fn(),
  setMode: vi.fn(),
  folder: vi.fn(),
  workspaces: [{ id: "w1", name: "Misty" }] as { id: string; name: string; projectId?: string }[],
}));
vi.mock("@api/native/invoke", () => ({ invoke: mocks.invoke }));
vi.mock("@api/client/request", () => ({ apiRequest: vi.fn(), apiResponse: vi.fn() }));
vi.mock("@api/accountEvents", () => ({ subscribeAccountEvents: mocks.events }));
vi.mock("@misty/agent-kit/host/queuedMessages", async (original) => ({
  ...(await original<object>()),
  queuedMessageTopic: "queued_message",
  listQueuedMessages: mocks.list,
}));
vi.mock("@misty/agent-kit/conversation/conversationsApi", async (original) => ({
  ...(await original<object>()),
  listConversations: mocks.conversations,
}));
vi.mock("@features/agents", () => ({ engineRunId: async (key: string) => `run:${key}` }));
vi.mock("@features/agents/composerControls", () => ({
  chooseMode: mocks.setMode,
  useCollaborationStore: { getState: () => ({ load: async () => undefined }) },
  useComposerChoices: { getState: () => ({ load: async () => undefined, choose: mocks.choose }) },
}));
vi.mock("@features/spaces", () => ({
  useProjectRepositoryStore: { getState: () => ({ byProjectId: {} }) },
}));
vi.mock("./catalog", () => ({ getWorkspaceCatalog: () => ({ items: mocks.workspaces }) }));
vi.mock("./workspaceFolder", () => ({
  getWorkspaceFolders: () => ({ w1: "/code/misty" }),
  readWorkspaceFolder: mocks.folder,
}));
vi.mock("./sessionSaving", () => ({
  loadSavedTurns: async () => undefined,
  settleOpenTurns: async () => undefined,
  trackConversation: vi.fn(),
}));
vi.mock("./runPrompt", () => ({
  runKey: (workspace: string, turn: string) => `${workspace}-${turn}`,
  runPrompt: mocks.runPrompt,
}));

const store = () => useWorkspaceStructuredSessionStore.getState();
const message = (id: string, sessionId = "s1") => ({
  id,
  sessionId,
  op: "conversation.message",
  state: "waiting",
});
const taken = (id: string, more: object = {}) => ({
  turn: `queued_${id}`,
  mode: null,
  args: { session: "s1", text: `Text of ${id}` },
  files: [],
  ...more,
});
const finished = () =>
  mocks.invoke.mock.calls.flatMap(([command, args]) =>
    command === "host_queued_finish" ? [[args.id, args.refusal]] : [],
  );
const ran = () => mocks.runPrompt.mock.calls.map(([, text]) => text);
let waiting: ReturnType<typeof message>[] = [];
let stop = () => {};
const start = async () => {
  stop = followQueuedMessages({ account: "me", deviceId: "mac", scope: "scope" });
  await vi.advanceTimersByTimeAsync(10);
};

beforeEach(() => {
  vi.useFakeTimers();
  waiting = [];
  mocks.workspaces = [{ id: "w1", name: "Misty" }];
  mocks.list.mockImplementation(async () => waiting);
  mocks.events.mockReturnValue(() => undefined);
  mocks.folder.mockResolvedValue({ path: "/code/misty", git: null });
  mocks.invoke.mockImplementation(async (command: string, { id }: { id: string }) => {
    if (command === "host_queued_take") return taken(id);
    waiting = waiting.filter((item) => item.id !== id);
  });
  mocks.runPrompt.mockImplementation(async (session, _text, options) => {
    store().startRun(session.conversationId, { id: options.turn } as never);
    options.onStarted();
    return new Promise(() => undefined);
  });
  store().resetAll();
  useSessionRegistry.setState({ account: "me", sessionsById: {}, hydrated: true });
  useSessionRegistry.getState().upsertSession({
    sessionId: "s1",
    account: "me",
    workspaceId: "w1",
    agentName: "Fix it",
    provider: "claude",
    status: "idle",
  } as AgentSession);
});
afterEach(() => {
  stop();
  vi.useRealTimers();
  vi.resetAllMocks();
});

it("runs one message at a time, and the next when that turn is over", async () => {
  waiting = [message("a"), message("b")];
  await start();
  expect(ran()).toEqual(["Text of a"]);
  expect(finished()).toEqual([["a", null]]);

  store().appendEvent(
    "s1",
    "queued_a",
    "completed",
    {},
    { status: "completed", clearActive: true },
  );
  await vi.advanceTimersByTimeAsync(10);
  expect(ran()).toEqual(["Text of a", "Text of b"]);
});

it("uses the files and choices that came with the message", async () => {
  waiting = [message("a")];
  const file = { name: "a.png", mime_type: "image/png", data_url: "data:image/png;base64,AA==" };
  mocks.invoke.mockResolvedValueOnce(
    taken("a", {
      mode: "accept-edits",
      args: { session: "s1", text: "Look", model: "opus", effort: "high" },
      files: [file],
    }),
  );
  await start();
  expect(mocks.choose).toHaveBeenCalledWith("me", "s1", { model: "opus", effort: "high" });
  expect(mocks.setMode).toHaveBeenCalledWith("s1", "accept-edits");
  const [session, , options] = mocks.runPrompt.mock.calls[0]!;
  expect(session).toMatchObject({ conversationId: "s1", folder: "/code/misty", engine: "claude" });
  expect(options.files).toEqual([{ name: "a.png", mimeType: "image/png", dataUrl: file.data_url }]);
});

it("doesn't run a message twice when Misty closed before it could say it started", async () => {
  store().startRun("s1", { id: "run:w1-queued_a" } as never);
  store().appendEvent(
    "s1",
    "run:w1-queued_a",
    "completed",
    {},
    { status: "completed", clearActive: true },
  );
  waiting = [message("a")];
  await start();
  expect(mocks.runPrompt).not.toHaveBeenCalled();
  expect(finished()).toEqual([["a", null]]);
});

it("adds a conversation another device started", async () => {
  mocks.conversations.mockResolvedValue([
    {
      id: "s2",
      workspace_id: "w1",
      device_id: "mac",
      engine_id: "codex",
      title: "New",
      status: "idle",
      revision: 1,
    },
  ]);
  waiting = [message("a", "s2")];
  await start();
  expect(useSessionRegistry.getState().sessionsById.s2).toMatchObject({
    agentName: "New",
    provider: "codex",
    activeDeviceId: "local",
  });
  expect(mocks.runPrompt.mock.calls[0]![0]).toMatchObject({
    conversationId: "s2",
    engine: "codex",
  });
});

it("refuses a message whose workspace or folder is gone, and never runs it somewhere else", async () => {
  mocks.folder.mockRejectedValue(new Error("gone"));
  waiting = [message("a")];
  await start();
  expect(finished()).toEqual([["a", "That computer can't open this workspace's folder."]]);

  mocks.workspaces = [];
  waiting = [message("b")];
  window.dispatchEvent(new Event("online"));
  await vi.advanceTimersByTimeAsync(10);
  expect(finished()[1]).toEqual(["b", "That computer doesn't have this workspace anymore."]);
  expect(mocks.runPrompt).not.toHaveBeenCalled();
});

it("keeps a message it couldn't take, and tries again after a while", async () => {
  mocks.invoke.mockRejectedValueOnce(new Error("offline"));
  waiting = [message("a"), message("b")];
  await start();
  expect(mocks.runPrompt).not.toHaveBeenCalled();
  await vi.advanceTimersByTimeAsync(31_000);
  expect(ran()).toEqual(["Text of a"]);
});
