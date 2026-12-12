import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const local = vi.hoisted(() => ({
  spaces: vi.fn(),
  list: vi.fn(),
  messages: vi.fn(),
  forget: vi.fn(),
}));
const gateway = vi.hoisted(() => ({ conversations: vi.fn(), createConversation: vi.fn() }));
const imports = vi.hoisted(() => ({
  create: vi.fn(),
  items: vi.fn(),
  lease: vi.fn(),
  done: vi.fn(),
}));
const threads = vi.hoisted(() => ({ list: vi.fn(), update: vi.fn(), putSession: vi.fn() }));
const agents = vi.hoisted(() => ({ save: vi.fn(), remove: vi.fn(), account: "a" }));
const files = vi.hoisted(() => ({ giveFolder: vi.fn() }));
const ui = vi.hoisted(() => ({ notify: vi.fn() }));

vi.mock("@misty/ui", () => ({ notify: ui.notify }));
vi.mock("@/features/files", () => ({ disk: files }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/api/realtime/realtime_extras", () => ({
  realtimeConnectionId: () => "connection",
  onRealtimeConnection: () => () => undefined,
}));
vi.mock("@/features/agents/spaces-gateway/spaces_gateway", () => ({
  spaceIds: () => ["space"],
  spacesGateway: { get: () => gateway },
}));
vi.mock("@/features/agents/personal/agent_account", () => ({
  agentAccountId: () => agents.account,
}));
vi.mock("@/features/agents/personal/use_agents_store", () => ({
  thisComputerDeviceId: () => Promise.resolve("device"),
}));
vi.mock("@/features/agents/personal/save_agent", () => ({
  saveAgent: agents.save,
  removeAgent: agents.remove,
}));
vi.mock("@/features/agents/channel-threads/thread_api", () => ({ threadAPI: threads }));
vi.mock("@/features/agents/channel-threads/move_local_chats", () => ({
  importAPI: imports,
  importTime: (at: string) => at,
  nonceFor: (prefix: string, thread: string, id: string) =>
    Promise.resolve(`${prefix}_${thread}_${id}`),
  codeOf: () => undefined,
  statusOf: (error: unknown) => (error as { status?: number }).status ?? 0,
  waitForConnection: () => Promise.resolve("connection"),
}));
vi.mock("./local_channels_api", () => ({ localChannelsAPI: local }));

import { importItemOf, localText, moveLocalChannels } from "./move_local_channels";

const channel = {
  id: "local_channel_1",
  spaceId: "space",
  categoryId: "gone",
  title: "Scout",
  engineId: "claude",
  position: 0,
  createdAt: "2026-01-01T00:00:00Z",
  threads: [
    {
      id: "local_thread_main",
      title: "Scout",
      workingDir: "",
      engineId: "claude",
      engineSessionId: null,
      main: true,
      createdAt: "2026-01-01T00:00:00Z",
      folderExists: false,
    },
    {
      id: "local_thread_empty",
      title: "Nothing",
      workingDir: "",
      engineId: "claude",
      engineSessionId: null,
      main: false,
      createdAt: "2026-01-01T00:00:00Z",
      folderExists: false,
    },
  ],
};

const message = (id: string, kind: "person" | "agent", text: string) => ({
  id,
  seq: 1,
  kind,
  contentJson: JSON.stringify({ text }),
  createdAt: "2026-01-02T00:00:00Z",
});

beforeEach(() => {
  for (const mock of [
    ...Object.values(local),
    ...Object.values(gateway),
    ...Object.values(imports),
    ...Object.values(threads),
    agents.save,
    agents.remove,
    files.giveFolder,
    ui.notify,
  ])
    mock.mockReset();
  localStorage.clear();
  local.spaces.mockResolvedValue(["space", "left-space"]);
  local.list.mockResolvedValue([channel]);
  local.messages.mockImplementation((threadId: string) =>
    Promise.resolve(
      threadId === "local_thread_main"
        ? [message("m1", "person", "hi"), message("m2", "agent", "hello")]
        : [],
    ),
  );
  local.forget.mockResolvedValue(undefined);
  agents.save.mockResolvedValue({ id: "agent-1", revision: 1 });
  agents.remove.mockResolvedValue(undefined);
  files.giveFolder.mockResolvedValue({});
  imports.lease.mockResolvedValue({});
  threads.putSession.mockResolvedValue({});
  gateway.conversations.mockResolvedValue({
    conversations: [],
    categories: [{ id: "c", position: 0 }],
  });
  gateway.createConversation.mockResolvedValue({ id: "conv-1" });
  imports.create.mockResolvedValue({ id: "thread-1" });
  imports.items.mockResolvedValue({ last_seq: 2 });
  imports.done.mockResolvedValue({});
  threads.update.mockResolvedValue({});
  threads.list.mockResolvedValue({ threads: [] });
});

afterEach(() => localStorage.clear());

describe("moving local agent channels into Single channels", () => {
  it("reads a local message's text", () => {
    expect(localText(message("m", "person", "hey"))).toBe("hey");
    expect(localText({ contentJson: "not json" })).toBe("not json");
  });

  it("turns a person's message and the agent's reply into import items", async () => {
    const person = await importItemOf("t", message("m1", "person", "hi"));
    expect(person).toMatchObject({
      kind: "person",
      client_nonce: "msg_t_m1",
      body: { text: "hi" },
    });
    const agent = await importItemOf("t", message("m2", "agent", "hello"));
    expect(agent).toMatchObject({
      kind: "agent",
      turn_nonce: "turn_t_m2",
      body: { done: true, message: { role: "assistant", content: "hello", state: "completed" } },
    });
  });

  it("makes a private agent and a Single channel, imports the history, then forgets it here", async () => {
    agents.account = "move-ok";
    await moveLocalChannels();
    expect(local.list).toHaveBeenCalledTimes(1);
    expect(local.list).toHaveBeenCalledWith("space", "move-ok");
    expect(agents.save).toHaveBeenCalledWith(
      expect.objectContaining({ name: "Scout", engine: "claude", project_id: "" }),
      undefined,
      { spaceId: "space" },
    );
    expect(gateway.createConversation).toHaveBeenCalledWith("space", "Scout", {
      kind: "agent",
      audience: "single",
      agentId: "agent-1",
      categoryId: null,
    });
    expect(imports.create).toHaveBeenCalledTimes(1);
    expect(imports.items.mock.calls[0]![1]).toHaveLength(2);
    expect(imports.done).toHaveBeenCalledTimes(1);
    expect(local.forget).toHaveBeenCalledWith("local_channel_1");
    expect(ui.notify).toHaveBeenCalledWith({
      message: "Moved 1 agent channel from this computer into its Space.",
    });
  });

  it("keeps the local channel when the import isn't confirmed, and picks up where it left off", async () => {
    agents.account = "move-later";
    imports.done.mockRejectedValueOnce(new Error("down"));
    await moveLocalChannels();
    expect(local.forget).not.toHaveBeenCalled();
    expect(ui.notify).toHaveBeenCalledWith(expect.objectContaining({ tone: "error" }));
    await moveLocalChannels();
    expect(agents.save).toHaveBeenCalledTimes(1);
    expect(gateway.createConversation).toHaveBeenCalledTimes(1);
    expect(imports.create).toHaveBeenCalledTimes(1);
    expect(local.forget).toHaveBeenCalledWith("local_channel_1");
  });

  it("leaves a channel on this computer when the Space refuses it, and says so once", async () => {
    agents.account = "move-refused";
    gateway.createConversation.mockRejectedValue({ status: 403 });
    await moveLocalChannels();
    expect(local.forget).not.toHaveBeenCalled();
    expect(agents.remove).toHaveBeenCalledWith("agent-1");
    const stored = JSON.parse(
      localStorage.getItem("misty:local-channel-moves:v1:move-refused") ?? "{}",
    ) as { channels?: Record<string, { agentId?: string }> };
    expect(stored.channels?.local_channel_1?.agentId).toBeUndefined();
    expect(ui.notify).toHaveBeenCalledWith({
      message:
        "Misty couldn't make a single agent channel for Scout, so it stays on this computer.",
    });
  });

  it("retries cleanly when the agent didn't reach the Space", async () => {
    agents.account = "move-unpublished";
    agents.save.mockResolvedValueOnce({ id: "personal_local", revision: 0 });
    await moveLocalChannels();
    expect(agents.remove).toHaveBeenCalledWith("personal_local");
    expect(gateway.createConversation).not.toHaveBeenCalled();
    expect(local.forget).not.toHaveBeenCalled();
    expect(ui.notify).not.toHaveBeenCalledWith(
      expect.objectContaining({ message: expect.stringContaining("couldn't make") }),
    );
    await moveLocalChannels();
    expect(gateway.createConversation).toHaveBeenCalledWith(
      "space",
      "Scout",
      expect.objectContaining({ agentId: "agent-1" }),
    );
    expect(local.forget).toHaveBeenCalledWith("local_channel_1");
  });

  it("moves a thread with only an engine session, and gives its folder before finishing", async () => {
    agents.account = "move-session";
    local.list.mockResolvedValue([
      {
        ...channel,
        threads: [
          {
            ...channel.threads[1]!,
            engineSessionId: "session-1",
            workingDir: "/work/here",
            folderExists: true,
          },
          { ...channel.threads[0]!, workingDir: "/gone", folderExists: false },
        ],
      },
    ]);
    const order: string[] = [];
    files.giveFolder.mockImplementation(() => {
      order.push("folder");
      return Promise.resolve({});
    });
    imports.done.mockImplementation(() => {
      order.push("done");
      return Promise.resolve({});
    });
    await moveLocalChannels();
    expect(imports.create).toHaveBeenCalledTimes(2);
    expect(threads.putSession).toHaveBeenCalledWith(
      "space",
      "conv-1",
      "thread-1",
      expect.objectContaining({ body: expect.objectContaining({ sessionId: "session-1" }) }),
    );
    expect(files.giveFolder).toHaveBeenCalledTimes(1);
    expect(files.giveFolder).toHaveBeenCalledWith({ agentId: "agent-1", path: "/work/here" });
    expect(order.slice(0, 2)).toEqual(["folder", "done"]);
  });

  it("keeps the agent it made when the Space refuses the channel for a passing reason", async () => {
    agents.account = "move-down";
    gateway.createConversation.mockRejectedValueOnce({ status: 503 });
    await moveLocalChannels();
    expect(agents.remove).not.toHaveBeenCalled();
    await moveLocalChannels();
    expect(agents.save).toHaveBeenCalledTimes(1);
    expect(local.forget).toHaveBeenCalledWith("local_channel_1");
  });

  it("remembers a refused channel once", async () => {
    agents.account = "move-refused-twice";
    gateway.createConversation.mockRejectedValue({ status: 403 });
    await moveLocalChannels();
    await moveLocalChannels();
    const stored = JSON.parse(
      localStorage.getItem("misty:local-channel-moves:v1:move-refused-twice") ?? "{}",
    ) as { reported?: string[] };
    expect(stored.reported).toEqual(["local_channel_1"]);
  });
});
