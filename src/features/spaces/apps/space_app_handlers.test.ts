import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  api: {
    members: vi.fn(),
    openDirectMessage: vi.fn(),
    conversations: vi.fn(),
    sendConversationMessage: vi.fn(),
    sendMessage: vi.fn(),
    roles: vi.fn(),
  },
  notify: vi.fn(),
  openRoute: vi.fn(),
  files: {
    calls: { "files.list": vi.fn(async () => ({ files: [] })) },
    watch: vi.fn(() => () => {}),
  },
  rooms: {
    calls: { "room.read": vi.fn(async () => null) },
    agentsChanged: vi.fn(),
    subscribe: vi.fn(() => () => {}),
  },
  appCalls: {
    calls: { "calls.leave": vi.fn(async () => undefined) },
    watchChannels: vi.fn(() => () => {}),
    watchCurrent: vi.fn(() => () => {}),
  },
  createRooms: vi.fn(),
  agentListeners: new Set<() => void>(),
  watchControl: vi.fn(() => () => {}),
  appEntry: vi.fn(),
}));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: mocks.api,
}));
vi.mock("@misty/ui", async (original) => ({
  ...(await original<object>()),
  notify: mocks.notify,
}));
vi.mock("@/shared/lib/open_route", () => ({ requestOpenRoute: mocks.openRoute }));
vi.mock("./artifact_app_files", () => ({ createArtifactFileCalls: () => mocks.files }));
vi.mock("./space_rooms", () => ({
  ROOM_TOPICS: ["room", "room.frames"],
  createSpaceRooms: (...args: unknown[]) => {
    mocks.createRooms(...args);
    return mocks.rooms;
  },
}));
vi.mock("./app_calls", () => ({ createAppCalls: () => mocks.appCalls }));
vi.mock("./app_screen", () => ({ watchAgentControl: mocks.watchControl }));
vi.mock("./third_party_apps", () => ({ appEntry: mocks.appEntry }));
vi.mock("./app_agents", () => ({
  appAgents: () => [{ id: "agent-1", name: "Scout" }],
  onAppAgents: (_instance: string, listener: () => void) => {
    mocks.agentListeners.add(listener);
    return () => mocks.agentListeners.delete(listener);
  },
}));
vi.mock("@/features/spaces/list/use_spaces_store", async () => {
  const { create } = await import("zustand");
  return {
    useSpacesStore: create(() => ({
      membersBySpace: {} as Record<string, unknown[]>,
      presenceBySpace: {} as Record<string, unknown[]>,
    })),
  };
});

import { SpaceRequestError } from "@/features/spaces/api/api";
import type { SpaceMember } from "@/features/spaces/api/dto/member_types";
import { useAccountPresence } from "@/shared/lib/account_presence";
import { useMemberAgents } from "@/features/spaces/list/member_agents";
import { useSpacesStore } from "@/features/spaces/list/use_spaces_store";
import { useSpaceRolesStore } from "@/features/spaces/roles/use_space_roles";
import { createSpaceAppHandlers, type AppHostContext } from "./space_app_handlers";
import { HostError, PROTOCOL_VERSIONS } from "./protocol";

const SPACE = "space-1";

const member = (user_id: string, name: string): SpaceMember => ({
  space_id: SPACE,
  user_id,
  name,
  email: `${user_id}@example.com`,
  role: "member",
  read_message_seq: 0,
  avatar_version: 1,
  joined_at: "2026-11-01T00:00:00Z",
});

function source<T>(value: T) {
  const listeners = new Set<(next: T) => void>();
  return {
    get: () => value,
    subscribe: (listener: (next: T) => void) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    push(next: T) {
      value = next;
      for (const listener of listeners) listener(next);
    },
  };
}

function context(more: Partial<AppHostContext> = {}) {
  const theme = source<unknown>({ mode: "dark" });
  const route = source({ path: "/", params: {} as Record<string, string> });
  const navigate = vi.fn();
  const ctx: AppHostContext = {
    appId: "sketch",
    appName: "Sketch",
    instance: "inst-1",
    space: { id: SPACE, name: "Studio", description: "Our room", isMod: true },
    me: { user_id: "me", name: "Me", role: "owner" },
    permissions: ["files.read"],
    theme,
    route,
    navigate,
    files: { pickFiles: vi.fn(), saved: vi.fn() },
    ...more,
  };
  return { ctx, theme, route, navigate, handlers: createSpaceAppHandlers(ctx) };
}

beforeEach(() => {
  for (const fn of Object.values(mocks.api)) fn.mockReset();
  mocks.api.members.mockResolvedValue({
    members: [member("me", "Me"), member("ana", "Ana Lopez"), member("ben", "Ben")],
  });
  mocks.api.roles.mockResolvedValue([
    { id: "role-mods", name: "Mods", mentionable: true, position: 1 },
    { id: "role-quiet", name: "Quiet", mentionable: false, position: 0 },
  ]);
  mocks.api.conversations.mockResolvedValue({
    conversations: [
      { id: "conv-general", title: "General", voice: false },
      { id: "conv-voice", title: "Lounge", voice: true },
    ],
  });
  mocks.api.sendConversationMessage.mockResolvedValue({ message: { id: "msg-1" } });
  mocks.api.sendMessage.mockResolvedValue({ message: { id: "msg-2" } });
  mocks.api.openDirectMessage.mockResolvedValue({ id: "dm-ana" });
  mocks.appEntry.mockReturnValue({ manifest: { category: "canvas" } });
  useSpaceRolesStore.setState({ bySpace: {} });
  useSpacesStore.setState({ membersBySpace: {}, presenceBySpace: {} });
  useMemberAgents.setState({ bySpace: {} });
  useAccountPresence.setState({ byUser: {} });
  mocks.agentListeners.clear();
});

afterEach(() => {
  vi.clearAllMocks();
});

describe("hello", () => {
  it("tells the app where it is, who it serves and what it may use", async () => {
    const { handlers } = context();
    const hello = (await handlers.call("hello", { protocol: PROTOCOL_VERSIONS[0] })) as Record<
      string,
      unknown
    >;
    expect(hello).toMatchObject({
      app_id: "sketch",
      category: "canvas",
      space: { id: SPACE, name: "Studio", description: "Our room", is_mod: true },
      me: { user_id: "me", name: "Me", role: "owner", tone: expect.any(String) },
      theme: { mode: "dark" },
      route: { path: "/", params: {} },
      permissions: ["files.read"],
      protocol: PROTOCOL_VERSIONS[0],
    });
    const offers = hello.offers as { calls: string[]; topics: string[] };
    expect(offers.calls).toEqual(
      expect.arrayContaining(["chat.post", "files.list", "room.read", "calls.leave"]),
    );
    expect(offers.topics).toEqual(expect.arrayContaining(["theme", "room.frames"]));
  });

  it("refuses a protocol it doesn't speak", async () => {
    const { handlers } = context();
    await expect(handlers.call("hello", { protocol: 999 })).rejects.toMatchObject({
      code: "unsupported",
    });
  });

  it("leaves out a category the registry doesn't name", async () => {
    mocks.appEntry.mockReturnValue(undefined);
    const { handlers } = context();
    const hello = (await handlers.call("hello", {})) as Record<string, unknown>;
    expect(hello).not.toHaveProperty("category");
    expect(hello.protocol).toBe(PROTOCOL_VERSIONS[0]);
  });
});

describe("routes and members", () => {
  it("moves the app to the route it asks for", async () => {
    const { handlers, navigate } = context();
    await handlers.call("route.navigate", {
      route: { path: "/board", params: { id: "7" } },
      replace: true,
    });
    expect(navigate).toHaveBeenCalledWith({ path: "/board", params: { id: "7" } }, true);
    await expect(handlers.call("route.navigate", { route: {} })).rejects.toMatchObject({
      code: "invalid",
    });
  });

  it("lists the Space's members with their tones", async () => {
    const { handlers } = context();
    const listed = (await handlers.call("members.list", {})) as { user_id: string; tone: string }[];
    expect(listed.map((person) => person.user_id)).toEqual(["me", "ana", "ben"]);
    expect(listed[1]!.tone).toEqual(expect.any(String));
  });

  it("finds people and mentionable roles matching what was typed", async () => {
    const { handlers } = context();
    await expect(handlers.call("members.mentionables", { query: "@an" })).resolves.toEqual([
      { kind: "member", id: "ana", name: "Ana Lopez" },
    ]);
    await expect(handlers.call("members.mentionables", { query: "o" })).resolves.toEqual([
      { kind: "member", id: "ana", name: "Ana Lopez" },
      { kind: "role", id: "role-mods", name: "Mods" },
    ]);
    expect(mocks.api.roles).toHaveBeenCalledTimes(1);
    await handlers.call("members.mentionables", {});
    expect(mocks.api.roles).toHaveBeenCalledTimes(1);
  });

  it("refuses a call it doesn't offer", async () => {
    const { handlers } = context();
    await expect(handlers.call("nope.do", {})).rejects.toMatchObject({ code: "unsupported" });
  });
});

describe("chat.post", () => {
  it("posts text, mentions, links and a card into a channel by its name", async () => {
    const { handlers } = context();
    const result = await handlers.call("chat.post", {
      target: { channel: "#general" },
      spans: [
        { kind: "text", text: "Hi " },
        { kind: "text", text: "" },
        { kind: "mention", mention: { kind: "member", id: "ana" } },
        { kind: "mention", mention: { kind: "role", id: "role-mods" } },
        { kind: "link", url: "/spaces/space-1/chat", text: "chat" },
        { kind: "link", url: "https://example.com", text: "site" },
        { kind: "link", url: "https://example.com/raw" },
      ],
      card: { title: "Board", detail: "Three notes", route: { params: { file: "art_1" } } },
    });
    expect(result).toEqual({ message_id: "msg-1" });
    const [space, channel, spans] = mocks.api.sendConversationMessage.mock.calls[0]!;
    expect([space, channel]).toEqual([SPACE, "conv-general"]);
    expect(spans).toEqual([
      { type: "text", text: "Hi " },
      { type: "mention", user_id: "ana", label: "Ana Lopez" },
      { type: "mention", role_id: "role-mods", label: "Mods" },
      { type: "link", label: "chat", url: "/spaces/space-1/chat" },
      { type: "text", text: "site (https://example.com)" },
      { type: "text", text: "https://example.com/raw" },
      { type: "text", text: "\n" },
      { type: "link", label: "Board", url: expect.stringContaining("?file=art_1") },
      { type: "text", text: "\nThree notes" },
    ]);
  });

  it("posts into a direct message with someone in the Space", async () => {
    const { handlers } = context();
    await expect(
      handlers.call("chat.post", { target: { dm: "ana" }, spans: [{ kind: "text", text: "Yo" }] }),
    ).resolves.toEqual({ message_id: "msg-2" });
    expect(mocks.api.sendMessage).toHaveBeenCalledWith("dm-ana", [{ type: "text", text: "Yo" }]);
  });

  it.each([
    [{ dm: "me" }, [{ kind: "text", text: "x" }], "invalid"],
    [{ dm: "stranger" }, [{ kind: "text", text: "x" }], "invalid"],
    [{ channel: "nowhere" }, [{ kind: "text", text: "x" }], "not_found"],
    [{ channel: "Lounge" }, [{ kind: "text", text: "x" }], "not_found"],
    [{}, [{ kind: "text", text: "x" }], "invalid"],
    [{ channel: "general" }, "text", "invalid"],
    [{ channel: "general" }, [], "invalid"],
    [{ channel: "general" }, [{ kind: "picture" }], "invalid"],
    [
      { channel: "general" },
      [{ kind: "mention", mention: { kind: "member", id: "x" } }],
      "invalid",
    ],
    [
      { channel: "general" },
      [{ kind: "mention", mention: { kind: "role", id: "role-quiet" } }],
      "invalid",
    ],
    [{ channel: "general" }, [{ kind: "mention", mention: { kind: "team" } }], "invalid"],
    [{ channel: "general" }, [{ kind: "link" }], "invalid"],
  ])("refuses %j with %j", async (target, spans, code) => {
    const { handlers } = context();
    await expect(handlers.call("chat.post", { target, spans })).rejects.toMatchObject({ code });
  });

  it("maps the server's refusals to the app's error codes", async () => {
    const { handlers } = context();
    for (const [status, code] of [
      [400, "invalid"],
      [403, "permission_denied"],
      [404, "not_found"],
      [409, "conflict"],
      [500, "internal"],
    ] as const) {
      mocks.api.sendConversationMessage.mockRejectedValueOnce(
        new SpaceRequestError("refused", status),
      );
      await expect(
        handlers.call("chat.post", {
          target: { channel: "conv-general" },
          spans: [{ kind: "text", text: "x" }],
        }),
      ).rejects.toEqual(new HostError(code, "refused"));
    }
    mocks.api.sendConversationMessage.mockRejectedValueOnce(new TypeError("boom"));
    await expect(
      handlers.call("chat.post", {
        target: { channel: "conv-general" },
        spans: [{ kind: "text", text: "x" }],
      }),
    ).rejects.toThrow("boom");
  });
});

describe("chat.open and chat.notify", () => {
  it("opens a channel or a direct message in the window", async () => {
    const { handlers } = context();
    await handlers.call("chat.open", { channel: "General" });
    await handlers.call("chat.open", { dm: "ben" });
    expect(mocks.openRoute.mock.calls).toEqual([
      ["/spaces/space-1/chat?conversation=conv-general"],
      ["/dms/dm-ana"],
    ]);
  });

  it("shows a notice to the person themselves", async () => {
    const { handlers } = context();
    await handlers.call("chat.notify", { user_id: "me", text: "  Done  " });
    expect(mocks.notify).toHaveBeenCalledWith({ message: "Done" });
    expect(mocks.api.sendMessage).not.toHaveBeenCalled();
  });

  it("messages someone else with a link back to the app", async () => {
    const { handlers } = context();
    await handlers.call("chat.notify", { user_id: "ana", text: "Look", route: {} });
    expect(mocks.api.openDirectMessage).toHaveBeenCalledWith("ana");
    expect(mocks.api.sendMessage).toHaveBeenCalledWith("dm-ana", [
      { type: "text", text: "Look\n" },
      { type: "link", label: "Sketch", url: expect.stringContaining("sketch") },
    ]);
  });

  it("refuses to notify someone outside the Space or with nothing to say", async () => {
    const { handlers } = context();
    await expect(
      handlers.call("chat.notify", { user_id: "stranger", text: "hi" }),
    ).rejects.toMatchObject({ code: "invalid" });
    await expect(
      handlers.call("chat.notify", { user_id: "ana", text: "  " }),
    ).rejects.toMatchObject({ code: "invalid" });
  });
});

describe("subscriptions", () => {
  it("sends the theme and route now and as they change", () => {
    const { handlers, theme, route } = context();
    const themes: unknown[] = [];
    const routes: unknown[] = [];
    const stopTheme = handlers.subscribe("theme", {}, (data) => themes.push(data), vi.fn());
    handlers.subscribe("route", {}, (data) => routes.push(data), vi.fn());
    theme.push({ mode: "light" });
    route.push({ path: "/x", params: {} });
    stopTheme();
    theme.push({ mode: "dark" });
    expect(themes).toEqual([{ mode: "dark" }, { mode: "light" }]);
    expect(routes).toEqual([
      { path: "/", params: {} },
      { path: "/x", params: {} },
    ]);
  });

  it("hands the other topics to their own watchers", () => {
    const { handlers } = context();
    const emit = vi.fn();
    const end = vi.fn();
    handlers.subscribe("files.watch", { accept: ["image/*"] }, emit, end);
    handlers.subscribe("calls.channels", {}, emit, end);
    handlers.subscribe("calls.current", {}, emit, end);
    handlers.subscribe("agents.control", {}, emit, end);
    handlers.subscribe("room", { key: "board" }, emit, end);
    handlers.subscribe("room.frames", { key: "board" }, emit, end);
    expect(mocks.files.watch).toHaveBeenCalledWith({ accept: ["image/*"] }, emit);
    expect(mocks.appCalls.watchChannels).toHaveBeenCalledWith(emit);
    expect(mocks.appCalls.watchCurrent).toHaveBeenCalledWith(emit);
    expect(mocks.watchControl).toHaveBeenCalledWith("inst-1", "me", emit);
    expect(mocks.rooms.subscribe).toHaveBeenCalledWith("room", { key: "board" }, emit, end);
    expect(mocks.rooms.subscribe).toHaveBeenCalledWith("room.frames", { key: "board" }, emit, end);
    expect(() => handlers.subscribe("weather", {}, emit, end)).toThrow(HostError);
  });

  it("follows who is here, what they're in and whose agent is working", () => {
    useSpacesStore.setState({
      membersBySpace: { [SPACE]: [member("me", "Me"), member("ana", "Ana"), member("ben", "Ben")] },
      presenceBySpace: {
        [SPACE]: [{ user_id: "ana", active: true, place: "app", item_id: "sketch" }],
      },
    });
    useAccountPresence.setState({ byUser: { ana: "idle" } });
    const { handlers } = context();
    const seen: unknown[] = [];
    const stop = handlers.subscribe("members.presence", {}, (data) => seen.push(data), vi.fn());
    expect(seen[0]).toEqual([
      { user_id: "me", state: "online", status: "online", working: false },
      { user_id: "ana", state: "online", status: "idle", working: false, app_id: "sketch" },
      { user_id: "ben", state: "offline", status: "offline", working: false },
    ]);
    useMemberAgents
      .getState()
      .receive(SPACE, "ben", [{ id: "a", name: "Scout", state: "working", doing: "" }]);
    useAccountPresence.setState({ byUser: { ana: "idle", ben: "online" } });
    useAccountPresence.setState({ byUser: { ana: "idle", ben: "online" } });
    useSpacesStore.setState({ presenceBySpace: { [SPACE]: [] } });
    expect(seen).toHaveLength(4);
    expect((seen[2] as { user_id: string; working: boolean }[])[2]).toEqual({
      user_id: "ben",
      state: "online",
      status: "online",
      working: true,
    });
    stop();
    useAccountPresence.setState({ byUser: {} });
    expect(seen).toHaveLength(4);
  });

  it("tells rooms when the app's agents change, until disposed", () => {
    const { handlers } = context();
    const options = mocks.createRooms.mock.calls[0]![2] as { agents(): unknown };
    expect(options.agents()).toEqual([{ id: "agent-1", name: "Scout" }]);
    for (const listener of mocks.agentListeners) listener();
    expect(mocks.rooms.agentsChanged).toHaveBeenCalledOnce();
    handlers.dispose?.();
    expect(mocks.agentListeners.size).toBe(0);
  });

  it("gives rooms no agents for an app with no instance", () => {
    context({ instance: undefined });
    const options = mocks.createRooms.mock.calls[0]![2] as { agents(): unknown };
    expect(options.agents()).toEqual([]);
  });
});
