import { sessionDestination } from "@/desktop/shell/DesktopLayout/build-page/workspaces/openWorkspaceSession";
vi.mock("@/desktop/shell/DesktopLayout/build-page/workspaces/openWorkspaceSession", () => ({
  sessionDestination: vi.fn(() => "/build?thread=task"),
}));
import type * as MistyUI from "@misty-ui/desktop";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { TooltipProvider } from "@misty-ui/desktop";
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
vi.mock("@misty-ui/desktop", async (original) => ({
  ...(await original<typeof MistyUI>()),
  notify: vi.fn(),
}));
vi.mock("@/desktop/shell/DesktopLayout/build-page/workspaces/workspaceFolder", () => ({
  useWorkspaceFolders: () => undefined,
}));
vi.mock("@/desktop/shell/DesktopLayout/build-page/workspaces/catalog", () => ({
  useWorkspaceCatalog: () => ({ items: [] }),
  useSpaceWorkspaces: () => ({ items: [] }),
}));
vi.mock("@/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@/shared/platform/openExternalLink", () => ({ openExternalLink: host.open }));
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
vi.mock("@/desktop/shell/DesktopLayout/navbar/useShellNavigation", () => ({
  revealDestination: host.reveal,
}));
vi.mock("@/features/app-windows", () => ({
  useSpaceWindowStore: (select: (s: unknown) => unknown) =>
    select({ identity: { spaceId: host.space } }),
}));
vi.mock("@/desktop/shell/DesktopLayout/navbar/shellModes", () => ({
  useNavigationOwner: () => ({ account: "alice", profile: "p", windowId: "w" }),
  navigationKey: (...args: unknown[]) => JSON.stringify(args),
  globalScopeKey: (a: string, p: string, w: string) => JSON.stringify([a, p, w, host.space]),
  globalPagePath: (route: string) => `/spaces/${host.space}/${route}`,
  localPagePath: (id: string, route: string) => `/spaces/${id}/${route}`,
}));
import { AgentDashboardContext, BottomBarModeContext } from "./bottomBarOpenContext";
import { ResourceStatus } from "./HostStatus";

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
      expect(sessionDestination).toHaveBeenCalledExactlyOnceWith(
        '["alice","p","w","one"]',
        session,
      ),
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
});
