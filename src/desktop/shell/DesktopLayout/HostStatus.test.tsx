import { sessionDestination } from "./workbench/workspaces/open_workspace_session";
vi.mock("./workbench/workspaces/open_workspace_session", () => ({
  sessionDestination: vi.fn(() => "/work?workspace=task"),
}));
import type * as MistyUI from "@misty/ui";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  invoke: vi.fn(),
  open: vi.fn(),
  copy: vi.fn(),
  sessions: vi.fn(),
  control: vi.fn(),
  channels: {} as Record<string, unknown>,
  threads: {} as Record<string, unknown>,
  conversations: [] as unknown[],
  openSurface: vi.fn(),
  reveal: vi.fn(),
  desktop: true,
  space: "one",
}));
vi.mock("@misty/ui", async (original) => ({
  ...(await original<typeof MistyUI>()),
  notify: vi.fn(),
}));
vi.mock("./workbench/workspaces/workspace_folder", () => ({
  useWorkspaceFolders: () => undefined,
}));
vi.mock("./workbench/workspaces/catalog", () => ({
  useWorkspaceCatalog: () => ({ items: [] }),
  requestWorkspace: { run: vi.fn() },
}));
vi.mock("@/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@/shared/platform/open_external_link", () => ({ openExternalLink: host.open }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => host.desktop }));
vi.mock("@/features/spaces", () => ({
  useWindowSpace: () => ({ id: host.space }),
  useSpaceConversationList: (id: string) => ({ data: id ? host.conversations : [] }),
}));
vi.mock("@/features/agents", () => ({
  agentThreadPath: (space: string, channel: string, thread: string) =>
    [space, channel, thread].join("/"),
  useThreadStore: (select: (state: unknown) => unknown) => select(host),
  readResourceSessions: host.sessions,
  controlResourceSession: host.control,
}));
vi.mock("./use_shell_navigation", () => ({ revealDestination: host.reveal }));
vi.mock("@/features/app-windows", () => ({
  useSpaceWindowStore: (select: (s: unknown) => unknown) =>
    select({ identity: { spaceId: host.space } }),
}));
vi.mock("./shell_modes", () => ({
  useNavigationOwner: () => ({ account: "alice", profile: "p", windowId: "w" }),
  navigationKey: (...args: unknown[]) => JSON.stringify(args),
  globalScopeKey: (a: string, p: string, w: string) => JSON.stringify([a, p, w, host.space]),
  globalPagePath: (route: string) => `/spaces/${host.space}/${route}`,
  localPagePath: (id: string, route: string) => `/spaces/${id}/${route}`,
}));
import { AgentDashboardContext, BottomBarModeContext } from "./bottom_bar_open_context";
import { PortsStatus, ResourceStatus } from "./HostStatus";

const showPorts = () => (
  <TooltipProvider>
    <PortsStatus />
  </TooltipProvider>
);

beforeEach(() => {
  vi.resetAllMocks();
  host.space = "one";
  host.channels = {};
  host.threads = {};
  host.conversations = [];
  host.desktop = true;
  host.sessions.mockResolvedValue([]);
  Object.defineProperty(navigator, "clipboard", {
    configurable: true,
    value: { writeText: host.copy },
  });
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      disconnect() {}
      unobserve() {}
    },
  );
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  Reflect.deleteProperty(navigator, "clipboard");
});

describe("local host status", () => {
  it("suspends the footer inventory while the dashboard is visible and refreshes after close", async () => {
    const demo = (open: boolean) => (
      <AgentDashboardContext.Provider value={{ open, show: vi.fn() }}>
        <ResourceStatus />
      </AgentDashboardContext.Provider>
    );
    const view = render(demo(true));
    fireEvent(document, new Event("visibilitychange"));
    expect(host.sessions).not.toHaveBeenCalled();
    view.rerender(demo(false));
    await waitFor(() =>
      expect(host.sessions).toHaveBeenCalledExactlyOnceWith('["alice","p","w","one"]'),
    );
  });
  it("requests only this window’s sessions, opens the chosen PTY and invalidates old actions after a Space change", async () => {
    const session = {
      id: "mode-terminal-one",
      label: "Shell",
      folder: "/one",
      workspace: "one",
      state: "idle",
      binding: "bound",
      agent: null,
    };
    host.sessions.mockResolvedValue([session]);
    const show = () => (
      <BottomBarModeContext.Provider value={{ mode: "workbench", openSurface: host.openSurface }}>
        <ResourceStatus />
      </BottomBarModeContext.Provider>
    );
    const view = render(show());
    const select = async () => {
      fireEvent.click(await screen.findByRole("button", { name: /1 running terminal/ }));
      fireEvent.click(await screen.findByRole("radio", { name: "PTYs" }));
      fireEvent.click(await screen.findByRole("button", { name: "Open Shell in Terminal" }));
    };
    await select();
    await waitFor(() =>
      expect(sessionDestination).toHaveBeenCalledExactlyOnceWith('["alice","p","w","one"]', session),
    );
    expect(host.control).toHaveBeenCalledWith(
      '["alice","p","w","one"]',
      session,
      "reveal",
      expect.any(Function),
    );
    host.control.mockReturnValueOnce(new Promise<void>(() => {}));
    await select();
    const active = host.control.mock.lastCall?.[3];
    expect(active()).toBe(true);
    host.space = "two";
    host.sessions.mockResolvedValue([]);
    view.rerender(show());
    await screen.findByRole("button", { name: /0 running terminals/ });
    expect(active()).toBe(false);
    expect(host.sessions.mock.lastCall).toEqual(['["alice","p","w","two"]']);
    expect(screen.queryByText("Shell")).toBeNull();
    expect(sessionDestination).toHaveBeenCalledTimes(1);
  });

  it("renders real host usage and refreshes from the popover", async () => {
    host.invoke.mockResolvedValue({
      cpuPercent: 23.4,
      cpuCount: 8,
      memoryUsed: 4e9,
      memoryTotal: 16e9,
    });
    render(
      <TooltipProvider>
        <ResourceStatus />
      </TooltipProvider>,
    );
    fireEvent.click(await screen.findByRole("button", { name: /23% CPU.*25% RAM/ }));
    expect(await screen.findByText("RAM 4.0 GB of 16 GB")).toBeTruthy();
    host.invoke.mockResolvedValue({
      cpuPercent: 50,
      cpuCount: 8,
      memoryUsed: 8e9,
      memoryTotal: 16e9,
    });
    const refresh = screen.getByRole("button", { name: "Refresh" });
    await waitFor(() => expect(refresh.hasAttribute("disabled")).toBe(false));
    fireEvent.click(refresh);
    expect(await screen.findByRole("button", { name: /50% CPU.*50% RAM/ })).toBeTruthy();
  });

  it("loads only scoped terminal links until This computer is requested and drops them on a Space switch", async () => {
    host.invoke.mockImplementation(async (_, { device }) =>
      device
        ? ["http://localhost:8888"]
        : [
            "http://localhost:5173",
            "http://10.1.1.1:9999",
            "file:///tmp/path",
            "http://localhost:8090?secret",
            "https://localhost:99999",
          ],
    );
    const view = render(showPorts());
    fireEvent.click(await screen.findByRole("button", { name: "Ports, 1 reported in Terminal" }));
    const origin = "http://localhost:5173";
    fireEvent.click(await screen.findByRole("button", { name: `Copy ${origin}` }));
    await waitFor(() => expect(host.copy).toHaveBeenCalledWith(origin));
    fireEvent.click(screen.getByRole("button", { name: `Open ${origin}` }));
    await waitFor(() => expect(host.open).toHaveBeenCalledWith(origin));
    expect(
      host.invoke.mock.calls.every(
        ([, args]) => args.device === false && args.modeScope === '["alice","p","w","one"]',
      ),
    ).toBe(true);
    fireEvent.click(screen.getByRole("button", { name: "This computer" }));
    expect(await screen.findByText("http://localhost:8888")).toBeTruthy();
    host.space = "two";
    host.invoke.mockResolvedValue([]);
    view.rerender(showPorts());
    expect(screen.queryByText("http://localhost:8888")).toBeNull();
    await screen.findByRole("button", { name: "Ports, 0 reported in Terminal" });
    expect(host.invoke.mock.lastCall?.[1]).toEqual({
      device: false,
      modeScope: '["alice","p","w","two"]',
    });
  });

  it("rechecks a reported link before use and fails closed on revocation", async () => {
    host.invoke.mockResolvedValue(["http://127.0.0.1:3000"]);
    render(showPorts());
    fireEvent.click(await screen.findByRole("button", { name: /1 reported in Terminal/ }));
    const button = await screen.findByRole("button", { name: "Open http://127.0.0.1:3000" });
    host.invoke.mockResolvedValue([]);
    fireEvent.click(button);
    await screen.findByText("No local ports reported.");
    expect(host.open).not.toHaveBeenCalled();
  });

  it("does not call native APIs outside the app", () => {
    host.desktop = false;
    render(
      <>
        <ResourceStatus />
        <PortsStatus />
      </>,
    );
    expect(host.invoke).not.toHaveBeenCalled();
    expect(screen.queryByRole("button")).toBeNull();
  });
});

it("jumps to locally running, readable agent threads without exposing other people, remote turns or history", async () => {
  const sample = (id: string, turn = {}, channel = {}, context = {}) => {
    const place = {
      spaceId: "one",
      channelId: id,
      projectId: "alpha",
      agentId: "bot",
      threadId: id,
    };
    host.conversations.push({ id, kind: "agent", title: "Agent", space_id: "one", ...channel });
    host.channels[id] = {
      place,
      threads: [{ id, space_id: "one", conversation_id: id, open: true, title: id }],
      titles: {},
    };
    host.threads[id] = {
      place: { ...place, ...context },
      live: {
        abc: {
          mine: true,
          userId: "alice",
          message: { state: "streaming", content: "private prompt" },
          ...turn,
        },
      },
    };
  };
  sample("Mine");
  sample("Wrong owner", { userId: "elsewhere" });
  sample("Finished", { message: { state: "completed" } });
  sample("Other computer", { mine: false });
  sample("Revoked", {}, { readable: false });
  sample("Archived", {}, { archived_at: "then" });
  sample("Other Space", {}, { space_id: "two" });
  sample("Human chat", {}, { kind: "text" });
  sample("Moved", {}, {}, { channelId: "missing" });
  render(
    <BottomBarModeContext.Provider value={{ mode: "workbench", openSurface: host.openSurface }}>
      <ResourceStatus />
    </BottomBarModeContext.Provider>,
  );
  fireEvent.click(await screen.findByRole("button", { name: /0 running terminals/ }));
  const chats = await screen.findAllByRole("button", { name: /Open agent thread/ });
  expect(chats).toHaveLength(1);
  expect(screen.queryByText("private prompt")).toBeNull();
  expect(screen.queryByRole("button", { name: "End Mine" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Open agent thread Mine" }));
  expect(host.reveal).toHaveBeenCalledWith("one/Mine/Mine", expect.any(Function));
  expect(host.control).not.toHaveBeenCalled();
});
