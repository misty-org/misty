import { beforeEach, expect, it, vi } from "vitest";
import {
  bindProjectSession,
  changeSavedSession,
  openBoundSessionThread,
  prepareSessionResume,
  readProjectSession,
  resolveBoundAgentName,
  scanProjectSessions,
  verifySessionAccess,
  type SessionAccess,
} from "./session_import";
const host = vi.hoisted(() => ({
  invoke: vi.fn(),
  stored: new Map<string, { ids: string[] }>(),
  allowed: true,
  deviceId: "dev-mac",
  personal: true,
  agents: [
    {
      id: "agent-codex",
      name: "Codex Agent",
      engine: "codex",
      enabled: true,
      space_id: "mine",
      owner_user_id: "person",
    },
    {
      id: "agent-claude",
      name: "Claude Agent",
      engine: "claude",
      enabled: true,
      space_id: "mine",
      owner_user_id: "person",
    },
  ] as Record<string, unknown>[],
  conversations: [
    {
      id: "ch-codex",
      space_id: "mine",
      agent_id: "agent-codex",
      kind: "agent",
      audience: "single",
      created_by_user_id: "person",
      readable: true,
      permissions: ["messages.write"],
      participants: [{ user_id: "person" }],
    },
    {
      id: "ch-claude",
      space_id: "mine",
      agent_id: "agent-claude",
      kind: "agent",
      audience: "single",
      created_by_user_id: "person",
      readable: true,
      permissions: ["messages.write"],
      participants: [{ user_id: "person" }],
    },
  ] as Record<string, unknown>[],
  threads: [
    {
      id: "thread-1",
      space_id: "mine",
      conversation_id: "ch-codex",
      maker_user_id: "person",
      imported: false,
      importing: false,
      members: ["person"],
    },
  ] as Record<string, unknown>[],
  openRoute: vi.fn(),
  loadChannel: vi.fn().mockResolvedValue(undefined),
}));
vi.mock("@/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("./personal/use_agents_store", () => ({
  thisComputerDeviceId: async () => host.deviceId,
}));
vi.mock("./personal/personal_agents_store", () => ({
  usePersonalAgentsStore: {
    getState: () => ({
      accountId: "person",
      agents: host.agents,
      error: "",
      load: async () => undefined,
    }),
  },
}));
vi.mock("./spaces-gateway/spaces_gateway", () => ({
  spacesGateway: {
    get: () => ({
      store: {
        getState: () => ({
          snapshotReady: true,
          referenceOnly: false,
          spaces: [{ id: "mine", is_personal: host.personal, owner_user_id: "person" }],
        }),
      },
      conversations: async () => ({ conversations: host.conversations }),
      chatPath: (spaceId: string, query: URLSearchParams) => `/spaces/${spaceId}/chat?${query}`,
    }),
  },
}));
vi.mock("./channel-threads/thread_api", () => ({
  threadAPI: {
    list: async () => ({ threads: host.threads }),
  },
}));
vi.mock("./channel-threads/thread_store", () => ({
  loadChannel: host.loadChannel,
}));
vi.mock("@/shared/lib/open_route", () => ({
  requestOpenRoute: host.openRoute,
}));
const checkout = {
  account: "person",
  profile: "personal",
  windowId: "window-2",
  spaceId: "mine",
  folder: "/work/local",
  remoteKey: "github.com/owner/repository",
};
const access: SessionAccess = { project: "app", checkout, current: () => host.allowed };
const row = { engine: "pi", id: "b".repeat(64), title: "Pi session", modifiedMs: 121 };
const extra = { engine: "codex", id: "a".repeat(64), title: "Other session", modifiedMs: 120 };
const listing = { version: 1, sessions: [extra, row] };
const providers = ["claude", "codex", "pi"].map((id) => ({
  id,
  scopedSessionImportVersion: 1,
  supportsSessionImport: true,
}));
const item = { ...row, provider: "Pi", saved: false };
const content = {
  engine: row.engine,
  id: row.id,
  title: "Unpublished title",
  messages: [{ role: "user", text: "private thought" }],
};
beforeEach(() => {
  host.stored.clear();
  host.allowed = true;
  host.personal = true;
  host.deviceId = "dev-mac";
  host.openRoute.mockReset();
  host.loadChannel.mockReset().mockResolvedValue(undefined);
  host.invoke.mockReset();
  host.invoke.mockImplementation(async (command, args) => {
    if (command === "engine_providers_list") return providers;
    if (command === "engine_sessions_discover")
      return args.validateOnly ? { version: 1, sessions: [] } : listing;
    if (command === "settings_session_state")
      return { revision: 1, state: host.stored.get(args.scope) ?? null };
    if (command === "settings_session_commit") {
      host.stored.set(args.scope, args.document);
      return {};
    }
    if (command === "engine_session_import") return content;
    if (command === "thread_workspace_bind_session")
      return {
        threadId: "thread-1",
        channelId: args.request.channelId,
        agentId: args.request.agentId,
        created: true,
      };
    throw Error("Unexpected command");
  });
});

it("indexes just the chosen opaque ids and refreshes the list without reading messages", async () => {
  expect((await scanProjectSessions(access)).map((entry) => entry.provider)).toEqual([
    "Pi",
    "Codex",
  ]);
  await changeSavedSession(access, row.id, true);
  await changeSavedSession(access, extra.id, true);
  await changeSavedSession(access, row.id, false);
  const list = await scanProjectSessions(access);
  expect(list.map((entry) => entry.saved)).toEqual([false, true]);
  expect([...host.stored.values()]).toEqual([{ ids: [extra.id] }]);
  expect([...host.stored.keys()][0]).toMatch(/^cli-session-refs\.v1:[a-f0-9]{64}$/);
  expect(host.invoke.mock.calls.some(([op]) => op === "engine_session_import")).toBe(false);
});
it.each(["account", "profile", "spaceId", "folder", "remoteKey", "project"])(
  "keeps imported ids out of another %s",
  async (field) => {
    await changeSavedSession(access, row.id, true);
    const other = { ...access, checkout: { ...checkout } };
    if (field === "project") other.project = "different";
    else Object.assign(other.checkout, { [field]: "different" });
    expect((await scanProjectSessions(other)).every((entry) => !entry.saved)).toBe(true);
  },
);
it("removes a stale reference without opening the changed transcript or deleting the CLI file", async () => {
  await changeSavedSession(access, row.id, true);
  host.invoke
    .mockResolvedValueOnce(providers)
    .mockResolvedValueOnce({ version: 1, sessions: [extra] });
  const list = await scanProjectSessions(access);
  const stale = list.find((entry) => entry.missing)!;
  expect(stale.id).toBe(row.id);
  await expect(readProjectSession(access, stale)).rejects.toThrow();
  await changeSavedSession(access, stale.id, false);
  expect([...host.stored.values()]).toEqual([{ ids: [] }]);
  expect(host.invoke.mock.calls.every(([op]) => op !== "engine_session_import")).toBe(true);
});
it.each([
  ["legacy scan", [row]],
  ["unknown version", { ...listing, version: 2 }],
  ["large scan", { ...listing, sessions: Array(51).fill(row) }],
  ["duplicate", { ...listing, sessions: [row, row] }],
  ["path", { ...listing, sessions: [{ ...row, path: "/private/history.json" }] }],
  ["unapproved engine", { ...listing, sessions: [{ ...row, engine: "unknown" }] }],
  ["bad id", { ...listing, sessions: [{ ...row, id: "../x" }] }],
] as const)("refuses %s", async (_, invalid) => {
  host.invoke.mockResolvedValueOnce(providers).mockResolvedValueOnce(invalid);
  await expect(scanProjectSessions(access)).rejects.toThrow();
  expect(host.stored.size).toBe(0);
});
it.each([
  ["wrong id", { ...content, id: extra.id }],
  ["wrong provider", { ...content, engine: extra.engine }],
  ["tool message", { ...content, messages: [{ role: "tool", text: "payload" }] }],
  [
    "malformed",
    { ...content, messages: [{ role: "assistant", text: "hello", url: "https://example.com" }] },
  ],
  ["excess messages", { ...content, messages: Array(201).fill({ role: "user", text: "x" }) }],
] as const)("rejects the entire import for %s", async (_, reply) => {
  host.invoke.mockResolvedValueOnce(reply);
  await expect(readProjectSession(access, item)).rejects.toThrow();
  expect(host.stored.size).toBe(0);
});
it("rejects over-budget UTF-8, stale grants and the wrong validation response", async () => {
  host.invoke.mockResolvedValueOnce({
    ...content,
    messages: [{ role: "user", text: "多".repeat(700_000) }],
  });
  await expect(readProjectSession(access, item)).rejects.toThrow();
  host.invoke.mockResolvedValueOnce(listing);
  await expect(verifySessionAccess(access)).rejects.toThrow();
  host.invoke.mockImplementationOnce(async () => {
    host.allowed = false;
    return providers;
  });
  await expect(scanProjectSessions(access)).rejects.toThrow();
  expect(host.invoke).toHaveBeenLastCalledWith("engine_providers_list");
});

it("keeps Pi preview-only even if the host advertises canResume and rejects binding Pi", async () => {
  host.invoke.mockResolvedValueOnce({ ...content, canResume: true });
  const preview = await readProjectSession(access, item);
  expect(preview.canResume).toBe(false);
  await expect(prepareSessionResume(access, item)).rejects.toThrow();
  await expect(
    bindProjectSession(access, item, {
      id: "ch-codex",
      channelId: "ch-codex",
      agentId: "agent-codex",
      name: "Codex Agent",
    }),
  ).rejects.toThrow();
});

it("prepares eligible Personal targets, binds Codex, detects duplicate imports, and opens verified bound threads", async () => {
  const codexItem = { ...extra, provider: "Codex", saved: false };
  const review = await prepareSessionResume(access, codexItem);
  expect(review.imported).toBeUndefined();
  expect(review.targets).toEqual([
    { id: "ch-codex", channelId: "ch-codex", agentId: "agent-codex", name: "Codex Agent" },
  ]);
  const bound = await bindProjectSession(access, codexItem, review.targets[0]!);
  expect(bound).toEqual({
    threadId: "thread-1",
    channelId: "ch-codex",
    agentId: "agent-codex",
    created: true,
  });
  expect(host.loadChannel).toHaveBeenCalledOnce();

  // Duplicate import detected on prepare when discover returns bound
  host.invoke
    .mockImplementationOnce(async () => providers)
    .mockImplementationOnce(async () => ({
      version: 1,
      sessions: [
        {
          ...extra,
          bound: { threadId: "thread-1", channelId: "ch-codex", agentId: "agent-codex" },
        },
      ],
    }));
  const duplicate = await prepareSessionResume(access, codexItem);
  expect(duplicate).toEqual({
    targets: [],
    imported: {
      threadId: "thread-1",
      channelId: "ch-codex",
      agentId: "agent-codex",
      name: "Codex Agent",
    },
  });

  // Opening a verified bound thread navigates in Personal
  await openBoundSessionThread(access, {
    threadId: "thread-1",
    channelId: "ch-codex",
    agentId: "agent-codex",
  });
  expect(host.openRoute).toHaveBeenCalledWith(
    "/spaces/mine/chat?conversation=ch-codex&thread=thread-1",
    true,
  );

  // Strict 3-key validator still rejects 4-field bind/imported replies at runtime
  await expect(
    openBoundSessionThread(
      access,
      bound as unknown as {
        threadId: string;
        channelId: string;
        agentId: string;
      },
    ),
  ).rejects.toThrow();
  await expect(
    openBoundSessionThread(
      access,
      duplicate.imported! as unknown as {
        threadId: string;
        channelId: string;
        agentId: string;
      },
    ),
  ).rejects.toThrow();

  // Verified bound agent name falls back when channel does not match agent
  expect(
    await resolveBoundAgentName(access, {
      threadId: "thread-1",
      channelId: "ch-codex",
      agentId: "agent-codex",
    }),
  ).toBe("Codex Agent");
  expect(
    await resolveBoundAgentName(access, {
      threadId: "thread-1",
      channelId: "ch-claude",
      agentId: "agent-codex",
    }),
  ).toBe("a private agent");

  // Revoked Personal Space refuses prepare and open
  host.personal = false;
  await expect(prepareSessionResume(access, codexItem)).rejects.toThrow();
  await expect(
    openBoundSessionThread(access, {
      threadId: "thread-1",
      channelId: "ch-codex",
      agentId: "agent-codex",
    }),
  ).rejects.toThrow();
});
