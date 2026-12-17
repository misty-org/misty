import { beforeEach, expect, it, vi } from "vitest";
import { agentChannels, askAgentInThread, knownAgentChannel } from "./agent_channel";
import { offerPrivateChannel } from "./offer_private_channel";
import { openAgentThread } from "./open_agent_thread";

const env = vi.hoisted(() => ({
  account: "me",
  space: "design",
  session: 1,
  permitted: true,
  agent: {
    id: "scout",
    name: "Scout",
    space_id: "design",
    project_id: "",
    owner_user_id: "me",
    enabled: true,
    revision: 1,
  },
  list: vi.fn(),
  create: vi.fn(),
  createThread: vi.fn(),
  send: vi.fn(),
  notify: vi.fn(),
  open: vi.fn(),
  channels: {} as Record<string, unknown>,
}));

vi.mock("@misty/ui", () => ({ notify: env.notify }));
vi.mock("@/api/client/session", () => ({ readAPISessionGeneration: () => env.session }));
vi.mock("@/features/app-windows", () => ({
  spaceWindow: () => ({ spaceId: env.space, key: env.space }),
}));
vi.mock("@/features/account/core", () => ({
  useUserStore: { getState: () => ({ me: { id: env.account } }) },
}));
vi.mock("@/features/agents/personal/agent_account", () => ({ agentAccountId: () => env.account }));
vi.mock("@/features/agents/personal/personal_agents_store", () => ({
  usePersonalAgentsStore: { getState: () => ({ accountId: "me", agents: [env.agent] }) },
}));
vi.mock("@/features/agents/channel-threads/thread_api", () => ({}));
vi.mock("@/features/agents/channel-threads/thread_actions", () => ({
  createThread: env.createThread,
}));
vi.mock("@/features/agents/channel-threads/thread_runner", () => ({ sendThreadMessage: env.send }));
vi.mock("@/features/agents/channel-threads/thread_store", () => ({
  useThreadStore: { getState: () => ({ channels: env.channels }) },
  threadPlaceOf: (thread: { id: string }, place: object) => ({ ...place, threadId: thread.id }),
}));
vi.mock("@/features/agents/spaces-gateway/spaces_gateway", () => {
  const gateway = {
    conversations: env.list,
    createConversation: env.create,
    canCreatePrivateChannel: () => env.permitted,
    chatPath: (spaceId: string, query: URLSearchParams) =>
      `/spaces/${spaceId}/social/misty?${query}`,
  };
  return {
    spaceIds: () => ["design", "elsewhere"],
    spacesGateway: { maybe: () => gateway, get: () => gateway },
  };
});

beforeEach(() => {
  vi.clearAllMocks();
  Object.assign(env, { account: "me", space: "design", session: 1, permitted: true });
  Object.assign(env.agent, { project_id: "", owner_user_id: "me" });
  env.channels = {};
  env.create.mockResolvedValue({ id: "new-private" });
});

it("finds agent sessions without a project and preserves linked projects and read access", async () => {
  const channel = { kind: "agent", agent_id: "scout", project_id: null, readable: true };
  env.list.mockResolvedValue({
    conversations: [
      { ...channel, id: "free", created_at: "2026-10-01" },
      { ...channel, id: "project", project_id: "p1", created_at: "2026-11-01" },
      { ...channel, id: "hidden", readable: false },
      { ...channel, id: "other", agent_id: "another" },
    ],
  });
  expect(await agentChannels("scout", "design")).toEqual([
    { agentId: "scout", spaceId: "design", channelId: "free", projectId: "" },
    { agentId: "scout", spaceId: "design", channelId: "project", projectId: "p1" },
  ]);
  expect(env.create).not.toHaveBeenCalled();
});

it("opens existing project-free channels without sending and asks only on an explicit request", async () => {
  env.list.mockResolvedValue({
    conversations: [{ kind: "agent", agent_id: "scout", id: "solo", project_id: null }],
  });
  env.createThread.mockResolvedValue({ id: "review" });
  openAgentThread("scout", undefined, env.open);
  await vi.waitFor(() =>
    expect(env.open).toHaveBeenCalledWith("/spaces/design/social/misty?conversation=solo"),
  );
  expect(env.createThread).not.toHaveBeenCalled();
  expect(env.send).not.toHaveBeenCalled();
  const result = await askAgentInThread("scout", "Summarize", "design");
  const channel = { agentId: "scout", channelId: "solo", spaceId: "design", projectId: "" };
  expect(env.createThread).toHaveBeenCalledExactlyOnceWith(channel, {
    title: "Summarize",
    open: false,
    members: ["me"],
  });
  expect(result).toEqual({ ...channel, threadId: "review" });
  expect(env.send).toHaveBeenCalledExactlyOnceWith(result, "scout", "Summarize");
  expect(env.create).not.toHaveBeenCalled();
});

it("shows a retry error instead of a creation prompt when the home channel list fails", async () => {
  env.list.mockRejectedValue(new Error("offline"));
  openAgentThread("scout", undefined, env.open);
  await vi.waitFor(() =>
    expect(env.notify).toHaveBeenCalledExactlyOnceWith({
      message: "Couldn’t load the agent’s channels. Try again.",
      tone: "error",
    }),
  );
  expect(env.open).not.toHaveBeenCalled();
  expect(env.create).not.toHaveBeenCalled();
});

it.each([{ space: "elsewhere" }, { session: 2 }])(
  "does not navigate a delayed agent lookup after switching context %s",
  async (next) => {
    env.list.mockResolvedValue({
      conversations: [{ kind: "agent", id: "solo", agent_id: "scout", project_id: null }],
    });
    openAgentThread("scout", undefined, env.open);
    Object.assign(env, next);
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(env.open).not.toHaveBeenCalled();
    expect(env.notify).not.toHaveBeenCalled();
    expect(env.create).not.toHaveBeenCalled();
  },
);

it("does not resolve a project-free agent in a different Space, even from cached channels", async () => {
  const channel = { kind: "agent", agent_id: "scout", id: "other", project_id: null };
  env.list.mockImplementation((id) =>
    Promise.resolve({
      conversations: id === "elsewhere" ? [channel] : [],
    }),
  );
  env.channels = { other: { place: { spaceId: "elsewhere", agentId: "scout", projectId: "" } } };
  expect(knownAgentChannel("scout")).toBeUndefined();
  expect(await agentChannels("scout")).toEqual([]);
  expect(await agentChannels("scout", "elsewhere")).toEqual([]);
  await expect(askAgentInThread("scout", "private", "design")).rejects.toThrow("no agent channel");
  expect(env.create).not.toHaveBeenCalled();
});

it.each([
  { readable: false },
  { project_member: false },
  { agent_unavailable: "private" },
  { permissions: ["messages.read"] },
])("does not create a replacement channel after an explicit denial %s", async (denial) => {
  env.agent.project_id = "p1";
  env.list.mockResolvedValue({
    conversations: [
      { kind: "agent", agent_id: "scout", id: "restricted", project_id: "p1", ...denial },
    ],
  });
  await expect(askAgentInThread("scout", "private", "design")).rejects.toThrow("no agent channel");
  expect(env.create).not.toHaveBeenCalled();
});

it("creates only a single-person channel after an explicit choice, with no prompt or folder", async () => {
  expect(offerPrivateChannel("scout", env.open)).toBe(true);
  expect(env.create).not.toHaveBeenCalled();
  const { action } = env.notify.mock.calls[0]![0];
  expect(action.label).toBe("Create private channel");
  action.onSelect();
  action.onSelect();
  expect(env.create).toHaveBeenCalledOnce();
  expect(env.create).toHaveBeenCalledWith("design", "Scout", {
    kind: "agent",
    audience: "single",
    agentId: "scout",
    categoryId: null,
  });
  await vi.waitFor(() =>
    expect(env.open).toHaveBeenCalledWith("/spaces/design/social/misty?conversation=new-private"),
  );
});

it.each([{ account: "other" }, { space: "elsewhere" }, { session: 2 }, { permitted: false }])(
  "does not create a channel after a scope or permission change %s",
  (next) => {
    offerPrivateChannel("scout", env.open);
    Object.assign(env, next);
    env.notify.mock.calls[0]![0].action.onSelect();
    expect(env.create).not.toHaveBeenCalled();
    expect(env.open).not.toHaveBeenCalled();
  },
);

it("keeps new private channels scoped to an owned, project-free agent", () => {
  env.agent.owner_user_id = "another";
  expect(offerPrivateChannel("scout", env.open)).toBe(false);
  env.agent.owner_user_id = "me";
  env.agent.project_id = "p1";
  expect(offerPrivateChannel("scout", env.open)).toBe(false);
  expect(env.notify).not.toHaveBeenCalled();
});
