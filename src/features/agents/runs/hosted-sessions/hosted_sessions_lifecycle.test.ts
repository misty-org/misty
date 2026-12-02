import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type * as BrowserModule from "@/features/browser";
const mocks = vi.hoisted(() => ({
  invoke: vi.fn(async (_command: string, _args?: unknown) => undefined as unknown),
  sign: vi.fn(async (grants: unknown[]) =>
    grants.map((_, index) => ({ payload: `p${index}`, signature: `s${index}` })),
  ),
  account: { id: "account-1" },
  webTab: vi.fn((_scope: string) => undefined as undefined | { viewId: string }),
  appPage: vi.fn((_scope: string) => undefined as undefined | string),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@/api/deployment/api", () => ({ resolveAPIBase: async () => "https://api.example" }));
vi.mock("@/api/client", () => ({ apiRequest: async () => ({ state: "running" }) }));
vi.mock("@/features/agents/runs/local-run/local_run_events", () => ({
  watchAllRunEvents: () => () => undefined,
}));
vi.mock("@/features/account/core", () => ({
  useUserStore: { getState: () => ({ me: { id: mocks.account.id } }) },
}));
vi.mock("@/features/agents/runs/invocations/api", () => ({
  aiSurfaceAPI: { settings: async () => ({ settings: { keep_awake_for_agents: false } }) },
}));
vi.mock("@/shared/platform/tauri", () => import("@/tests/mocks/tauri_host"));
vi.mock("@/features/app-windows/addresses/browser_home", () => ({
  browserHomeUrl: () => "misty://home",
  browserNewTabUrl: () => "misty://home",
}));
vi.mock("@/features/devices/api/native_devices", () => ({
  devicesNative: { signRunGrants: mocks.sign },
}));
vi.mock("@/features/browser", async (load) => ({
  ...(await load<typeof BrowserModule>()),
  webTabOfScope: mocks.webTab,
}));
vi.mock("@/features/agents/tabs/app_page_scopes", () => ({ appPageOfScope: mocks.appPage }));
vi.mock("@/features/agents/personal/use_agents_store", () => ({
  agentsDeviceSnapshot: async () => ({
    device: { id: "local-1", status: "online", displayName: "Mac mini" },
  }),
}));
vi.mock("@/features/agents/personal/use_agent_device_store", () => ({
  ensureAgentDevice: async () => ({ id: "device-b" }),
}));
import { endAllHostedSessions, startHostedSession } from "./hosted_sessions";
import { useHostedSessions } from "./hosted_sessions_state";

const job = (input: Record<string, unknown> = {}, overrides: Record<string, unknown> = {}) =>
  ({
    id: "job-1",
    runId: "invocation-1",
    nodeId: "browser_session_call",
    scopeId: "workspace:device-b",
    operation: "browser.session",
    attempt: 1,
    input: {
      scopeId: "workspace:device-b",
      url: "https://forms.example/apply",
      conversationId: "conversation-1",
      ...input,
    },
    config: { agentId: "agent-1" },
    ...overrides,
  }) as Parameters<typeof startHostedSession>[0];

const start = (input: Record<string, unknown> = {}, overrides: Record<string, unknown> = {}) =>
  startHostedSession(job(input, overrides), new AbortController().signal);
const commands = () => mocks.invoke.mock.calls.map(([command]) => command);
const session = () => useHostedSessions.getState().sessions[0]!;
type Signed = { tabs: Array<{ opaque_ref: string }> };

beforeEach(() => {
  vi.clearAllMocks();
  mocks.invoke.mockImplementation(async (command) =>
    command === "browser_webview_sleep" ? {} : undefined,
  );
  mocks.account.id = "account-1";
  useHostedSessions.setState({ sessions: [] });
});
afterEach(async () => {
  vi.useRealTimers();
  await endAllHostedSessions();
});

it("leaves app commands to the app's own window", async () => {
  await expect(start({ appCommand: "save" })).rejects.toThrow("app_window_unavailable");
});

it("refuses a job with no agent", async () => {
  await expect(start({}, { config: {} })).rejects.toThrow("invalid_browser_grant");
});

it("opens a second tab for a new page, reuses a tab already showing it, and closes one on request", async () => {
  await start();
  const second = (await start({ newTab: true, url: "https://docs.example/a" })) as Signed;
  const child = second.tabs[0]!.opaque_ref;
  expect(child).not.toBe(session().scopeId);
  expect(session().childScopes).toEqual([child]);
  mocks.invoke.mockClear();
  const again = (await start({ newTab: true, url: "https://docs.example/a#part" })) as Signed;
  expect(again.tabs[0]!.opaque_ref).toBe(child);
  expect(commands()).not.toContain("browser_webview_create");
  expect(await start({ closeScope: child })).toEqual({ closed: true });
  expect(session().childScopes).toEqual([]);
  await expect(start({ closeScope: child })).rejects.toThrow("unknown_tab");
});

it("hands the agent one of the person's open tabs it was given", async () => {
  await start();
  await expect(start({ useScope: "nowhere" })).rejects.toThrow("unknown_tab");
  mocks.webTab.mockReturnValue({ viewId: "view-9" });
  const used = (await start({ useScope: "person-tab" })) as Signed;
  expect(used.tabs[0]!.opaque_ref).toBe("person-tab");
  expect(mocks.invoke).toHaveBeenCalledWith("agent_workspace_bind_scope", {
    taskId: session().taskId,
    scopeId: "person-tab",
  });
  mocks.webTab.mockReturnValue(undefined);
  mocks.appPage.mockReturnValue("app-view");
  mocks.invoke.mockImplementation(async (command) => {
    if (command === "agent_workspace_bind_scope") throw new Error("bind failed");
    return undefined;
  });
  await expect(start({ useScope: "app-scope" })).rejects.toThrow("bind failed");
});

it("closes what it opened when the page can't be created", async () => {
  mocks.invoke.mockImplementation(async (command) => {
    if (command === "browser_webview_create") throw new Error("webview failed");
    return undefined;
  });
  await expect(start()).rejects.toThrow("webview failed");
  expect(commands()).toEqual(
    expect.arrayContaining(["browser_webview_close", "agent_workspace_release"]),
  );
  expect(useHostedSessions.getState().sessions).toHaveLength(0);
});

it("ends the session when its tab can't be signed", async () => {
  mocks.sign.mockRejectedValueOnce(new Error("sign failed"));
  await expect(start()).rejects.toThrow("sign failed");
  expect(useHostedSessions.getState().sessions).toHaveLength(0);
});

it("renews its lease while in use, and ends once idle, on another account or when renewal fails", async () => {
  vi.useFakeTimers();
  await start();
  await vi.advanceTimersByTimeAsync(10_000);
  expect(mocks.invoke).toHaveBeenCalledWith("agent_workspace_acquire", {
    request: expect.objectContaining({ renew: true, agentId: "agent-1" }),
  });
  mocks.account.id = "someone-else";
  await vi.advanceTimersByTimeAsync(10_000);
  expect(useHostedSessions.getState().sessions).toHaveLength(0);

  mocks.account.id = "account-1";
  await start();
  mocks.invoke.mockImplementation(async (command, args) => {
    if (
      command === "agent_workspace_acquire" &&
      (args as { request: { renew?: boolean } }).request.renew
    )
      throw new Error("lost");
    return undefined;
  });
  await vi.advanceTimersByTimeAsync(10_000);
  expect(useHostedSessions.getState().sessions).toHaveLength(0);

  mocks.invoke.mockImplementation(async () => undefined);
  await start();
  await vi.advanceTimersByTimeAsync(11 * 60_000);
  expect(useHostedSessions.getState().sessions).toHaveLength(0);
});
