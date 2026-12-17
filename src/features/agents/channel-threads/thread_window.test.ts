import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { cleanup, renderHook, waitFor } from "@testing-library/react";

const env = vi.hoisted(() => ({
  profile: "profile",
  windowId: "window",
  session: 1,
  account: "me",
  space: "space",
  routes: vi.fn(),
  channels: vi.fn(),
  list: vi.fn(),
  warn: vi.fn(),
  take: vi.fn(),
  change: vi.fn(),
  listen: vi.fn(),
  release: vi.fn(),
}));
vi.mock("@/api/client/session", () => ({
  readAPIAccountId: () => env.account,
  readAPISessionGeneration: () => env.session,
  isAPISignedOut: () => false,
  isAPISessionTransitioning: () => false,
}));
vi.mock("@/features/app-windows", () => ({
  currentProfile: () => ({ id: env.profile }),
  currentWindowId: () => env.windowId,
  spaceWindow: () => ({ spaceId: env.space }),
  takeThreadWindow: env.take,
  changeThreadWindow: env.change,
  onThreadReturn: env.listen,
}));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@/shared/platform/mobile", () => ({ isMobileApp: () => false }));
vi.mock("@/shared/lib/open_route", () => ({ requestOpenRoute: env.routes }));
vi.mock("@/features/agents/spaces-gateway/spaces_gateway", () => ({
  spacesGateway: {
    get: () => ({
      conversations: env.channels,
      chatPath: (space: string, query: URLSearchParams) => "/" + space + "?" + query.toString(),
    }),
  },
}));
vi.mock("./thread_api", () => ({ threadAPI: { list: env.list } }));
vi.mock("@misty/ui", () => ({ notify: env.warn }));
const place = {
  spaceId: "space",
  projectId: "project",
  agentId: "agent",
  channelId: "channel",
  threadId: "thread",
};
const route = { ...place, profile: "profile", account: "me" };
const channel = {
  space_id: "space",
  id: "channel",
  agent_id: "agent",
  project_id: "project",
  kind: "agent",
  permissions: ["messages.read"],
  readable: true,
};
const row = { space_id: "space", conversation_id: "channel", id: "thread", last_seq: 3 };
beforeEach(() => {
  vi.resetModules();
  vi.resetAllMocks();
  Object.assign(env, {
    account: "me",
    windowId: "window",
    space: "space",
    profile: "profile",
    session: 1,
  });
  env.channels.mockResolvedValue({ conversations: [channel] });
  env.list.mockResolvedValue({ threads: [row] });
  env.take.mockResolvedValue(undefined);
  env.listen.mockResolvedValue(env.release);
  env.change.mockResolvedValue(undefined);
});
afterEach(() => {
  cleanup();
  document.body.replaceChildren();
});

it("sends only identifiers once, rejects unrelated tickets and returns to the exact route", async () => {
  const { useThreadWindowRoutes, switchThreadWindow } = await import("./thread_window");
  const view = renderHook(() => useThreadWindowRoutes("me", "space"));
  const input = { ...place, body: "unsent", folder: "secret" };
  await Promise.all([
    switchThreadWindow("me", input, () => true),
    switchThreadWindow("me", input, () => true),
  ]);
  expect(env.change).toHaveBeenCalledExactlyOnceWith(route, expect.any(String), false);
  const callback = env.listen.mock.calls[0][0];
  callback("another");
  expect(env.routes).not.toHaveBeenCalled();
  const ticket = env.change.mock.calls[0][1];
  callback(ticket);
  await waitFor(() =>
    expect(env.routes).toHaveBeenCalledExactlyOnceWith("/space?conversation=channel&thread=thread"),
  );
  view.unmount();
  expect(env.release).toHaveBeenCalledOnce();
  callback(ticket);
  expect(env.routes).toHaveBeenCalledTimes(1);
});

it("uses a one-time opening route in the child, and offers Return only for its original thread", async () => {
  env.take.mockResolvedValue(route);
  const { useThreadWindowRoutes, switchThreadWindow, returningThread } =
    await import("./thread_window");
  const view = renderHook(() => useThreadWindowRoutes("me", "space"));
  await waitFor(() =>
    expect(env.routes).toHaveBeenCalledExactlyOnceWith("/space?conversation=channel&thread=thread"),
  );
  view.unmount();
  renderHook(() => useThreadWindowRoutes("me", "space"));
  expect(env.take).toHaveBeenCalledOnce();
  expect(returningThread("me", place)).toBe(true);
  expect(returningThread("me", { ...place, projectId: "other" })).toBe(false);
  await switchThreadWindow("me", place, () => true);
  expect(env.change).toHaveBeenCalledExactlyOnceWith(route, expect.any(String), true);
  env.session++;
  expect(returningThread("me", place)).toBe(false);
});

it.each([
  "window",
  "generation",
  "account",
  "profile",
  "space",
  "project",
  "channel",
  "channel access",
  "agent",
  "empty draft",
  "duplicate",
  "route",
  "importing",
])("refuses a stale %s before invocation", async (reason) => {
  const { switchThreadWindow } = await import("./thread_window");
  if (reason === "project")
    env.channels.mockResolvedValue({ conversations: [{ ...channel, project_id: "other" }] });
  if (reason === "channel")
    env.channels.mockResolvedValue({ conversations: [{ ...channel, id: "other" }] });
  if (reason === "agent")
    env.channels.mockResolvedValue({ conversations: [{ ...channel, agent_id: "other" }] });
  if (reason === "channel access")
    env.channels.mockResolvedValue({ conversations: [{ ...channel, readable: false }] });
  if (reason === "empty draft") env.list.mockResolvedValue({ threads: [{ ...row, last_seq: 0 }] });
  if (reason === "duplicate") env.list.mockResolvedValue({ threads: [row, row] });
  if (reason === "importing")
    env.list.mockResolvedValue({ threads: [{ ...row, importing: true }] });
  let current = true;
  const operation = switchThreadWindow("me", place, () => current);
  if (reason === "window") env.windowId = "another";
  if (reason === "profile") env.profile = "another";
  if (reason === "account") env.account = "another";
  if (reason === "space") env.space = "another";
  if (reason === "generation") env.session++;
  if (reason === "route") current = false;
  await operation;
  expect(env.change).not.toHaveBeenCalled();
  expect(env.routes).not.toHaveBeenCalled();
});
it.each(["account", "project", "agent", "terminal", "unmount"])(
  "never replays a handoff over %s",
  async (reason) => {
    env.take.mockResolvedValue(reason === "account" ? { ...route, account: "another" } : route);
    if (reason === "project")
      env.channels.mockResolvedValue({ conversations: [{ ...channel, project_id: "another" }] });
    if (reason === "agent")
      env.channels.mockResolvedValue({ conversations: [{ ...channel, agent_id: "another" }] });
    if (reason === "terminal") {
      const focus = document.createElement("textarea");
      focus.className = "xterm";
      document.body.append(focus);
      focus.focus();
    }
    const { useThreadWindowRoutes } = await import("./thread_window");
    const view = renderHook(() => useThreadWindowRoutes("me", "space"));
    if (reason === "unmount") view.unmount();
    await new Promise((resolve) =>
      queueMicrotask(() => queueMicrotask(() => queueMicrotask(() => resolve(null)))),
    );
    expect(env.routes).not.toHaveBeenCalled();
  },
);
