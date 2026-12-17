import { beforeEach, expect, it, vi } from "vitest";
import {
  createLinkedPromptDraft,
  listPrivateDraftChannels,
  listPrivateDraftComputers,
  listPrivateDraftModels,
  draftRequestForLocalAgent,
  listLocalAgentDraftTargets,
} from "./local_agent_draft";

const env = vi.hoisted(() => ({
  account: "me",
  session: 3,
  space: "space",
  owner: "me",
  create: vi.fn(),
  projects: vi.fn(),
  choose: vi.fn(),
  devices: vi.fn(),
  selectDevices: vi.fn(),
  listEngines: vi.fn(),
  invoke: vi.fn(),
  engine: "codex",
  picked: "",
  list: vi.fn(),
  channels: vi.fn(),
  open: vi.fn(),
  state: { accountId: "me", threadDrafts: {} as Record<string, string>, query: "", queryScope: "" },
  files: {} as Record<string, string[]>,
  replies: {} as Record<string, object>,
}));
vi.mock("@/features/agents/conversations/composer/controls/composer_choices", () => ({
  useComposerChoices: { getState: () => ({ choose: env.choose }) },
}));
vi.mock("@/api/client/device_headers", () => ({
  readDeviceHeaders: async () => ({ "X-Misty-Device": "this-mac" }),
}));
vi.mock("@/native/invoke", () => ({ invoke: env.invoke }));
vi.mock("@/features/agents/engines/engines_api", () => ({ listEngines: env.listEngines }));
vi.mock("@/features/engine-config/channels", () => ({
  OFFERED_ENGINES: ["claude", "codex", "grok", "agy"],
}));
vi.mock("@/features/agents/channel-threads/channel_hosting", async (importOriginal) => {
  const original = await importOriginal<Record<string, unknown>>();
  return {
    ...original,
    channelHostingAPI: { devices: env.devices },
    useChannelDevicesStore: {
      getState: () => ({ pickedByChannel: { private: env.picked } }),
      setState: env.selectDevices,
    },
  };
});
vi.mock("@/api/client/session", () => ({ readAPISessionGeneration: () => env.session }));
vi.mock("@/features/app-windows", () => ({ spaceWindow: () => ({ spaceId: env.space }) }));
vi.mock("@/features/agents/personal/agent_account", () => ({ agentAccountId: () => env.account }));
vi.mock("@/features/agents/personal/personal_agents_store", () => ({
  usePersonalAgentsStore: {
    getState: () => ({
      accountId: "me",
      agents: [
        {
          id: "agent",
          space_id: "space",
          name: "Scout",
          engine: env.engine,
          enabled: true,
          owner_user_id: env.owner,
        },
      ],
    }),
  },
}));
vi.mock("@/features/agents/spaces-gateway/spaces_gateway", () => ({
  spaceProjects: env.projects,
  spacesGateway: {
    get: () => ({
      conversations: env.channels,
      chatPath: (space: string, q: URLSearchParams) => "/" + space + "?" + q,
    }),
  },
}));
vi.mock("@/features/agents/channel-threads/thread_actions", () => ({ createThread: env.create }));
vi.mock("@/features/agents/channel-threads/thread_api", () => ({ threadAPI: { list: env.list } }));
vi.mock("@/features/agents/conversations/state/use_misty_store", () => ({
  useMistyStore: {
    getState: () => env.state,
    setState: (patch: object) => Object.assign(env.state, patch),
  },
}));
vi.mock("@/features/agents/conversations/composer/draft_attachments", () => ({
  useMistyDraftAttachments: { getState: () => ({ drafts: env.files, replies: env.replies }) },
}));
vi.mock("@/shared/lib/open_route", () => ({ requestOpenRoute: env.open }));

const channel = {
  id: "private",
  space_id: "space",
  title: "Quiet",
  kind: "agent",
  agent_id: "agent",
  created_by_user_id: "me",
  audience: "single",
  permissions: ["messages.write"],
  readable: true,
  participants: [{ user_id: "me" }],
};
const thread = {
  space_id: "space",
  conversation_id: "private",
  maker_user_id: "me",
  id: "t",
  title: "Review",
  members: [],
  open: true,
};
const target = {
  spaceId: "space",
  channelId: "private",
  threadId: "t",
  agentId: "agent",
  agentName: "Scout",
  threadName: "Review",
};
const scope = JSON.stringify(["me", "space", "private", "t"]);
beforeEach(() => {
  vi.resetAllMocks();
  env.space = "space";
  env.engine = "codex";
  env.picked = "";
  env.devices.mockResolvedValue({
    engine_id: "codex",
    devices: [
      { id: "this-mac", owner_user_id: "me", is_own: true, ready: true },
      { id: "other", owner_user_id: "me", is_own: true, ready: true },
    ],
  });
  env.listEngines.mockResolvedValue([{ id: "codex", installed: true }]);
  env.invoke.mockResolvedValue([{ id: "model", label: "Supported" }]);
  env.owner = "me";
  env.session = 3;
  env.account = "me";
  env.state = { accountId: "me", threadDrafts: {}, query: "", queryScope: "" };
  env.files = {};
  env.replies = {};
  env.list.mockResolvedValue({ threads: [thread] });
  env.channels.mockResolvedValue({ conversations: [channel] });
});

it("only lists owned private writable threads, never Human Chats, team agents or unavailable projects", async () => {
  env.channels.mockResolvedValue({
    conversations: [
      channel,
      ...[
        { kind: "text" },
        { audience: "direct" },
        { audience: "space" },
        { readable: false },
        { permissions: [] },
        { created_by_user_id: "other" },
        { project_member: false },
        { archived_at: "archived" },
        { participants: [{ user_id: "other" }] },
        { agent_unavailable: "removed" },
        { space_id: "other" },
      ].map((patch, i) => ({ ...channel, id: "other" + i, ...patch })),
    ],
  });
  env.list.mockResolvedValue({
    threads: [
      thread,
      { ...thread, importing: true },
      { ...thread, maker_user_id: "other" },
      { ...thread, members: ["other"] },
      { ...thread, conversation_id: "other" },
    ],
  });
  expect(await listLocalAgentDraftTargets("space")).toEqual([target]);
  expect(env.list).toHaveBeenCalledExactlyOnceWith("space", "private");
  expect(env.open).not.toHaveBeenCalled();
  expect(env.state.threadDrafts).toEqual({});
  env.owner = "other";
  expect(await listLocalAgentDraftTargets("space")).toEqual([]);
});

it("opens a local unsent draft only in the exact selected thread and preserves the foreground query", async () => {
  env.state.query = "another draft";
  env.state.queryScope = "sibling";
  env.state.threadDrafts = { sibling: "another draft" };
  await draftRequestForLocalAgent(target, "Review this change");
  expect(env.state.threadDrafts).toEqual({
    sibling: "another draft",
    [scope]: "Review this change",
  });
  expect(env.state.query).toBe("another draft");
  expect(env.state.queryScope).toBe("sibling");
  expect(env.open).toHaveBeenCalledExactlyOnceWith("/space?conversation=private&thread=t", true);
});

it("rejects sharing changes, absent targets and lost write access on second lookup", async () => {
  const [selected] = await listLocalAgentDraftTargets("space");
  for (const change of [
    { audience: "space" },
    { permissions: [] },
    { readable: false },
    { project_member: false },
  ]) {
    env.channels.mockResolvedValueOnce({ conversations: [{ ...channel, ...change }] });
    await expect(draftRequestForLocalAgent(selected, "review")).rejects.toThrow(
      "private destination",
    );
  }
  env.list.mockResolvedValueOnce({ threads: [] });
  await expect(draftRequestForLocalAgent(selected, "review")).rejects.toThrow(
    "private destination",
  );
  expect(env.open).not.toHaveBeenCalled();
  expect(env.state.threadDrafts).toEqual({});
});

it("rejects session and Space changes during the network lookup", async () => {
  env.list.mockImplementationOnce(async () => {
    env.session++;
    return { threads: [thread] };
  });
  await expect(draftRequestForLocalAgent(target, "review")).rejects.toThrow("account changed");
  env.list.mockImplementationOnce(async () => {
    env.space = "other";
    return { threads: [thread] };
  });
  await expect(draftRequestForLocalAgent(target, "review")).rejects.toThrow("original Space");
  expect(env.open).not.toHaveBeenCalled();
  expect(env.state.threadDrafts).toEqual({});
});

it("keeps a newer draft or pending attachment when another tool proposes a prompt", async () => {
  env.state.threadDrafts = { [scope]: "newer" };
  await expect(draftRequestForLocalAgent(target, "review")).rejects.toThrow("existing draft");
  expect(env.state.threadDrafts[scope]).toBe("newer");
  env.state.threadDrafts = {};
  env.files.t = ["photo"];
  await expect(draftRequestForLocalAgent(target, "review")).rejects.toThrow("existing draft");
  env.files = {};
  env.replies[scope] = { text: "another excerpt" };
  await expect(draftRequestForLocalAgent(target, "review")).rejects.toThrow("existing draft");
  expect(env.open).not.toHaveBeenCalled();
});

it("does not expose transport details or fall back to a public destination", async () => {
  env.list.mockRejectedValue(new Error("sensitive device details"));
  await expect(draftRequestForLocalAgent(target, "review")).rejects.toThrow("verify private agent");
  expect(env.open).not.toHaveBeenCalled();
});

it("only creates an empty private thread on request, then opens the prompt text locally", async () => {
  env.create.mockResolvedValue(thread);
  const [selected] = await listPrivateDraftChannels("space");
  expect(env.create).not.toHaveBeenCalled();
  await createLinkedPromptDraft(selected, "secret text", vi.fn());
  expect(env.create).toHaveBeenCalledExactlyOnceWith(
    { agentId: "agent", channelId: "private", projectId: "", spaceId: "space" },
    { title: "", open: true, members: [] },
  );
  expect(env.open).toHaveBeenCalledExactlyOnceWith("/space?conversation=private&thread=t", true);
  expect(env.state.threadDrafts[scope]).toBe("secret text");
});
it("blocks changed membership, lost ownership and cross-Space results without storing link text", async () => {
  const [selected] = await listPrivateDraftChannels("space");
  env.channels.mockResolvedValueOnce({ conversations: [{ ...channel, audience: "space" }] });
  await expect(createLinkedPromptDraft(selected, "secret", vi.fn())).rejects.toThrow();
  expect(env.create).not.toHaveBeenCalled();
  env.create.mockResolvedValueOnce({ ...thread, space_id: "other" });
  await expect(createLinkedPromptDraft(selected, "secret", vi.fn())).rejects.toThrow();
  env.create.mockImplementationOnce(() => {
    env.owner = "someone";
    return thread;
  });
  await expect(createLinkedPromptDraft(selected, "secret", vi.fn())).rejects.toThrow();
  expect(env.open).not.toHaveBeenCalled();
  expect(env.state.threadDrafts).toEqual({});
});
it("rechecks the session after creating an empty thread and never overwrites a prior draft", async () => {
  const [selected] = await listPrivateDraftChannels("space");
  env.create.mockResolvedValueOnce(thread);
  env.state.threadDrafts[scope] = "previous";
  await expect(createLinkedPromptDraft(selected, "secret", vi.fn())).rejects.toThrow(
    "existing draft",
  );
  env.create.mockImplementationOnce(() => {
    env.session++;
    return thread;
  });
  await expect(createLinkedPromptDraft(selected, "secret", vi.fn())).rejects.toThrow(
    "account changed",
  );
  expect(env.open).not.toHaveBeenCalled();
  expect(env.state.threadDrafts[scope]).toBe("previous");
});

const repo = { host: "gitlab.com", path: "org/team/main", url: "https://gitlab.com/org/team/main" };
const project = {
  id: "p",
  name: "Main",
  space_id: "space",
  role: "member",
  repository_url: "git@gitlab.com:org/team/main.git",
};
const matched = { ...channel, project_id: "p", project_name: "Main", project_member: true };

it("suggests only accessible projects with matching remotes, keeping the remaining channels available", async () => {
  env.channels.mockResolvedValue({
    conversations: [
      { ...channel, id: "other" },
      matched,
      { ...matched, id: "hidden", audience: "space" },
    ],
  });
  env.projects.mockResolvedValue({ projects: [project] });
  const choices = await listPrivateDraftChannels("space", repo);
  expect(choices.map((row) => [row.channelId, row.matchedRepository])).toEqual([
    ["private", repo],
    ["other", undefined],
  ]);
  expect(env.projects).toHaveBeenCalledExactlyOnceWith("space");
  expect(env.invoke).not.toHaveBeenCalled();
  expect(env.create).not.toHaveBeenCalled();
  for (const changed of [
    { archived_at: "now" },
    { role: "guest" },
    { space_id: "elsewhere" },
    { repository_url: "https://gitlab.com/org/another" },
  ]) {
    env.projects.mockResolvedValue({ projects: [{ ...project, ...changed }] });
    expect(
      (await listPrivateDraftChannels("space", repo)).every((row) => !row.matchedRepository),
    ).toBe(true);
    await expect(createLinkedPromptDraft(choices[0], "text", vi.fn())).rejects.toThrow(
      "linked project changed",
    );
  }
  expect(env.create).not.toHaveBeenCalled();
});

it("lists local CLI models only on demand and applies the chosen one only to the newly verified thread", async () => {
  const [target] = await listPrivateDraftChannels("space");
  expect(env.invoke).not.toHaveBeenCalled();
  expect(await listPrivateDraftModels(target, vi.fn())).toEqual([
    { id: "model", label: "Supported" },
  ]);
  expect(env.invoke).toHaveBeenCalledExactlyOnceWith("engine_models", { engine: "codex" });
  expect(env.create).not.toHaveBeenCalled();
  env.create.mockResolvedValue(thread);
  await createLinkedPromptDraft(target, "private", vi.fn(), "model");
  expect(env.create).toHaveBeenCalledExactlyOnceWith(
    { agentId: "agent", channelId: "private", projectId: "", spaceId: "space" },
    { title: "", open: true, members: [] },
  );
  expect(env.choose).toHaveBeenCalledExactlyOnceWith("me", "t", { model: "model", effort: "" });
  expect(env.state.threadDrafts[scope]).toBe("private");
});

const office = {
  id: "work",
  name: "Studio",
  platform: "macos",
  online: true,
  ready: true,
  owner_user_id: "me",
  is_own: true,
};

it("offers only owned, online computers which can run this exact agent CLI", async () => {
  const [target] = await listPrivateDraftChannels("space");
  expect(env.devices).not.toHaveBeenCalled();
  env.devices.mockResolvedValue({
    engine_id: "codex",
    devices: [
      office,
      { ...office, name: "Laptop", id: "this-mac" },
      ...[
        { platform: "ios" },
        { online: false },
        { ready: false },
        { is_own: false },
        { owner_user_id: "someone" },
      ].map((patch, i) => ({ ...office, ...patch, id: String(i) })),
    ],
  });
  expect(await listPrivateDraftComputers(target, vi.fn())).toEqual([
    { value: "work", label: "Studio" },
    { value: "this-mac", label: "Laptop (this computer)" },
  ]);
  expect(env.selectDevices).not.toHaveBeenCalled();
  env.devices.mockResolvedValueOnce({ engine_id: "claude", devices: [office] });
  await expect(listPrivateDraftComputers(target, vi.fn())).rejects.toThrow("CLI changed");
  await expect(createLinkedPromptDraft(target, "write", vi.fn(), undefined, "2")).rejects.toThrow(
    "no longer ready",
  );
  expect(env.create).not.toHaveBeenCalled();
});

it("selects a rechecked computer only in the channel picker after private draft confirmation", async () => {
  const [target] = await listPrivateDraftChannels("space");
  env.devices.mockResolvedValue({ engine_id: "codex", devices: [office] });
  env.create.mockResolvedValue(thread);
  await createLinkedPromptDraft(target, "private prompt", vi.fn(), undefined, "work");
  expect(env.devices).toHaveBeenCalledTimes(2);
  expect(env.devices).toHaveBeenLastCalledWith("space", "private");
  expect(env.selectDevices).toHaveBeenCalledOnce();
  const update = env.selectDevices.mock.calls[0][0]({
    pickedByChannel: { another: "stay" },
    byChannel: {},
  });
  expect(update.pickedByChannel).toEqual({ another: "stay", private: "work" });
  expect(update.localDeviceId).toBe("this-mac");
  expect(env.state.threadDrafts[scope]).toBe("private prompt");
  expect(JSON.stringify(env.create.mock.calls)).not.toContain("private prompt");
  expect(JSON.stringify(env.create.mock.calls)).not.toContain("work");
  expect(env.invoke).not.toHaveBeenCalled();
});

it("stops a device handoff after losing access or changing session during creation", async () => {
  const [target] = await listPrivateDraftChannels("space");
  env.devices.mockResolvedValueOnce({ engine_id: "codex", devices: [office] });
  env.create.mockResolvedValue(thread);
  await expect(
    createLinkedPromptDraft(target, "check", vi.fn(), undefined, "work"),
  ).rejects.toThrow("no longer ready");
  env.devices.mockImplementationOnce(async () => {
    env.session++;
    return { engine_id: "codex", devices: [office] };
  });
  await expect(listPrivateDraftComputers(target, vi.fn())).rejects.toThrow("account changed");
  expect(env.selectDevices).not.toHaveBeenCalled();
  expect(env.state.threadDrafts).toEqual({});
  expect(env.open).not.toHaveBeenCalled();
});

it("blocks requests for foreign devices, changed providers or accounts and unsupported models", async () => {
  const [target] = await listPrivateDraftChannels("space");
  env.picked = "other";
  expect(await listPrivateDraftModels(target, vi.fn())).toEqual([]);
  env.picked = "";
  env.devices.mockResolvedValueOnce({
    devices: [{ id: "this-mac", owner_user_id: "someone", ready: true, is_own: true }],
  });
  expect(await listPrivateDraftModels(target, vi.fn())).toEqual([]);
  env.listEngines.mockResolvedValueOnce([{ id: "codex", installed: false }]);
  expect(await listPrivateDraftModels(target, vi.fn())).toEqual([]);
  expect(env.invoke).not.toHaveBeenCalled();
  await expect(createLinkedPromptDraft(target, "test", vi.fn(), "url-model")).rejects.toThrow(
    "no longer available",
  );
  env.engine = "claude";
  await expect(createLinkedPromptDraft(target, "test", vi.fn(), "model")).rejects.toThrow(
    "private agent",
  );
  env.engine = "codex";
  env.invoke.mockImplementationOnce(async () => {
    env.session++;
    return [{ id: "model" }];
  });
  await expect(createLinkedPromptDraft(target, "test", vi.fn(), "model")).rejects.toThrow(
    "account changed",
  );
  expect(env.create).not.toHaveBeenCalled();
  expect(env.choose).not.toHaveBeenCalled();
  expect(env.state.threadDrafts).toEqual({});
});

it("never sets a model if the empty thread cannot accept this draft", async () => {
  const [target] = await listPrivateDraftChannels("space");
  env.state.threadDrafts[scope] = "keep";
  env.create.mockResolvedValue(thread);
  await expect(createLinkedPromptDraft(target, "test", vi.fn(), "model")).rejects.toThrow(
    "existing draft",
  );
  expect(env.choose).not.toHaveBeenCalled();
  env.state.threadDrafts = {};
  env.create.mockImplementationOnce(() => {
    env.channels.mockResolvedValueOnce({ conversations: [matched] });
    return thread;
  });
  await expect(createLinkedPromptDraft(target, "test", vi.fn(), "model")).rejects.toThrow(
    "agent changed",
  );
  expect(env.choose).not.toHaveBeenCalled();
  expect(env.open).not.toHaveBeenCalled();
});

it("pins local-only drafts to the calling desktop, including final device refresh", async () => {
  const [channel] = await listPrivateDraftChannels("space");
  const laptop = { ...office, id: "this-mac" };
  const write = (id: string) =>
    createLinkedPromptDraft(channel, "local-only question", vi.fn(), undefined, id, true);
  env.devices.mockResolvedValue({ engine_id: "codex", devices: [office, laptop] });
  await expect(write("work")).rejects.toThrow("no longer ready");
  await expect(write("")).rejects.toThrow("this computer");
  expect(env.create).not.toHaveBeenCalled();
  env.create.mockResolvedValue(thread);
  await write("this-mac");
  expect(env.create).toHaveBeenCalledOnce();
  expect(JSON.stringify(env.create.mock.calls)).not.toContain("local-only question");
  expect(env.state.threadDrafts[scope]).toBe("local-only question");
  expect(env.invoke).not.toHaveBeenCalled();
});

it("restricts private project links to the matching live channel and lists metadata only", async () => {
  env.channels.mockResolvedValue({
    conversations: [
      { ...channel, project_id: "p" },
      channel,
      { ...channel, project_id: "elsewhere" },
      { ...channel, project_id: "p", project_member: false },
      { ...channel, project_id: "p", audience: "space" },
    ],
  });
  expect(await listLocalAgentDraftTargets("space", "p")).toEqual([target]);
  expect(env.list).toHaveBeenCalledExactlyOnceWith(
    "space",
    "private",
    undefined,
    expect.any(AbortSignal),
  );
  env.list.mockResolvedValueOnce({ threads: [{ ...thread, members: ["me", "guest"] }] });
  expect(await listLocalAgentDraftTargets("space", "p")).toEqual([]);
  env.owner = "someone";
  expect(await listLocalAgentDraftTargets("space", "p")).toEqual([]);
  expect(env.open).not.toHaveBeenCalled();
  expect(env.create).not.toHaveBeenCalled();
  expect(env.state.threadDrafts).toEqual({});
});
