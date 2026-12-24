import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { FormFactorProvider, StackNavigator, TooltipProvider } from "@misty/ui";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { WorkScreen } from "./WorkScreen";
import { useMobileNavigation } from "@/mobile/shell/mobile_navigation";
import { setRealtimeConnectionId } from "@/api/realtime/realtime_extras";
import { useBotsStore } from "@/features/sessions/bots_store";
import { useSessionRegistry } from "@/features/sessions/session_registry";

const mock = vi.hoisted(() => ({
  api: vi.fn(),
  subscribe: vi.fn(),
  close: vi.fn(),
  setActiveHost: vi.fn(),
  state: {
    devices: [
      { id: "mac", name: "Studio Mac", online: true, main: true, remote_control: true },
    ] as Array<{
      id: string;
      name: string;
      online: boolean;
      main: boolean;
      remote_control: boolean;
    }>,
    activeHostId: "",
    loaded: true,
    error: "",
    load: vi.fn(),
    setActiveHost: (id: string) => {
      mock.state.activeHostId = id;
      mock.setActiveHost(id);
    },
  },
}));
vi.mock("@/api/client/request", () => ({ apiRequest: mock.api }));
vi.mock("@/features/account", () => ({
  useAuth: () => ({ user: { id: "user-1", username: "alex" } }),
}));
vi.mock("@/features/account/devices/remote_control", () => ({
  installRemoteControlRealtime: vi.fn(),
  computerDevicesOf: (devices: unknown[]) => devices,
  useHostsStore: (selector: (s: typeof mock.state) => unknown) => selector(mock.state),
}));
vi.mock("@/features/account/devices/host_transport", () => ({ hostSubscribe: mock.subscribe }));
vi.mock("@/mobile/screens/computers/RemoteFolderScreen", () => ({
  RemoteFolderScreen: () => null,
}));
vi.mock("./MobileBotThreadScreen", () => ({
  MobileBotThreadScreen: ({ botId }: { botId: string }) => (
    <div data-testid="mobile-bot-thread">Bot Thread: {botId}</div>
  ),
}));

const view = () =>
  render(
    <FormFactorProvider value="touch">
      <TooltipProvider>
        <StackNavigator
          label="Work"
          initialRoutes={[{ key: "work", render: () => <WorkScreen /> }]}
        />
      </TooltipProvider>
    </FormFactorProvider>,
  );

beforeEach(() => {
  useMobileNavigation.getState().reset();
  setRealtimeConnectionId("test");
  useBotsStore.setState({ account: "user-1", botsById: {}, hydrated: true });
  useSessionRegistry.setState({ sessionsById: {} });
  mock.state.devices = [
    { id: "mac", name: "Studio Mac", online: true, main: true, remote_control: true },
  ];
  mock.state.activeHostId = "";
  mock.api.mockImplementation(async (path: string) => {
    if (path === "/me/work-sync") {
      return {
        workspaces: [
          { id: "local-11111111-1111-1111-1111-111111111111", name: "Mobile UI" },
          { id: "local-22222222-2222-2222-2222-222222222222", name: "Archived", archived: true },
        ],
      };
    }
    return { bots: [] };
  });
  mock.subscribe.mockResolvedValue({
    close: mock.close,
    initial: {
      status: { folders: ["/sample/checkout"], running: 1, waiting: 1, terminals: 2, engines: 1 },
      runs: {
        engines: [{ session: "a", engine: "Codex", waiting: ["req"], run_id: "r" }],
        runs: [
          { run_id: "r", engine: "Codex", state: "waiting" },
          { run_id: "s", agent: "Claude", state: "running" },
        ],
      },
      terminals: [
        { id: "term-1", title: "zsh", seq: 1 },
        { id: "term-2", title: "bash", seq: 2 },
      ],
    },
  });
});

afterEach(() => {
  cleanup();
  setRealtimeConnectionId("");
  vi.clearAllMocks();
});

it("uses real Work groups with account catalog, authorized host data, and excludes ordinary shells from Activity", async () => {
  view();
  expect(await screen.findByText("Mobile UI")).toBeTruthy();
  expect(mock.api).toHaveBeenCalledWith("/me/work-sync");
  expect(screen.queryByText("Archived")).toBeNull();
  expect(screen.queryByText("Legacy machine")).toBeNull();
  expect(await screen.findByText("checkout")).toBeTruthy();
  expect(screen.getByRole("heading", { name: "Activity 2" })).toBeTruthy();
  expect(screen.queryByText("zsh")).toBeNull();
  expect(screen.queryByText("bash")).toBeNull();
  expect(screen.getAllByText("Codex")).toHaveLength(1);
  fireEvent.click(screen.getByText("Codex"));
  expect(await screen.findByText("Codex approval")).toBeTruthy();
});

it("hydrates owner Bots, displays computer name and online status, and opens MobileBotThreadScreen on tap", async () => {
  mock.state.devices = [
    { id: "mac", name: "Studio Mac", online: true, main: true, remote_control: true },
    { id: "linux", name: "Build Box", online: false, main: false, remote_control: true },
  ];
  useBotsStore.setState({
    account: "user-1",
    hydrated: true,
    botsById: {
      "bot-1": {
        botId: "bot-1",
        account: "user-1",
        name: "Deploy Bot",
        avatar: null,
        deviceId: "mac",
        deviceName: "Studio Mac",
        locationOverride: null,
        provider: "codex",
        model: "",
        instructions: "",
        sessionId: "sess-1",
        archived: false,
        createdAt: 1000,
        updatedAt: 2000,
        default_device_id: "mac",
        usual_space_id: null,
        permission_mode: "ask",
        daily_minutes_limit: 120,
        daily_usd_limit_cents: 500,
        card_version: 1,
        card: {
          job: "",
          provider: "codex",
          model: "",
          usual_space_id: null,
          allowed_spaces: [],
          allowed_projects: [],
          sites: [],
          open_web_enabled: false,
          command_line_enabled: false,
          allowed_network_hosts: [],
          approved_actions: [],
          permission_mode: "ask",
          daily_minutes_limit: 120,
          daily_usd_limit_cents: 500,
          default_device_id: "mac",
          automations_summary: [],
        },
        card_signature: "",
        signed_by_device_id: "",
        signed_at: null,
        requires_reconfirm: false,
        disabled_at: null,
        revision: 1,
      },
      "bot-2": {
        botId: "bot-2",
        account: "user-1",
        name: "Nightly Bot",
        avatar: null,
        deviceId: "linux",
        deviceName: "Build Box",
        locationOverride: null,
        provider: "claude",
        model: "",
        instructions: "",
        sessionId: "sess-2",
        archived: false,
        createdAt: 1000,
        updatedAt: 1500,
        default_device_id: "linux",
        usual_space_id: null,
        permission_mode: "ask",
        daily_minutes_limit: 120,
        daily_usd_limit_cents: 500,
        card_version: 1,
        card: {
          job: "",
          provider: "claude",
          model: "",
          usual_space_id: null,
          allowed_spaces: [],
          allowed_projects: [],
          sites: [],
          open_web_enabled: false,
          command_line_enabled: false,
          allowed_network_hosts: [],
          approved_actions: [],
          permission_mode: "ask",
          daily_minutes_limit: 120,
          daily_usd_limit_cents: 500,
          default_device_id: "linux",
          automations_summary: [],
        },
        card_signature: "",
        signed_by_device_id: "",
        signed_at: null,
        requires_reconfirm: false,
        disabled_at: null,
        revision: 1,
      },
    },
  });

  view();
  expect(await screen.findByText("Deploy Bot")).toBeTruthy();
  expect(screen.getByText("Nightly Bot")).toBeTruthy();
  expect(screen.getAllByText("Studio Mac").length).toBeGreaterThanOrEqual(1);
  expect(screen.getByText("Build Box")).toBeTruthy();
  expect(screen.getByText("Online")).toBeTruthy();
  expect(screen.getByText("Offline")).toBeTruthy();
  expect(screen.queryByText("Bots are stored on desktop.")).toBeNull();

  fireEvent.click(screen.getByText("Deploy Bot"));
  expect(await screen.findByTestId("mobile-bot-thread")).toBeTruthy();
  expect(screen.getByText("Bot Thread: bot-1")).toBeTruthy();
});

it("shows offline explanation when an offline remote computer is selected", async () => {
  mock.state.devices = [
    { id: "mac", name: "Studio Mac", online: true, main: true, remote_control: true },
    { id: "linux", name: "Build Box", online: false, main: false, remote_control: true },
  ];
  mock.state.activeHostId = "linux";

  view();
  await screen.findByText("Mobile UI");
  expect(mock.subscribe).not.toHaveBeenCalled();
  expect(screen.getByText("Device offline")).toBeTruthy();
});

it("does not fall back from a missing selected host", async () => {
  mock.state.activeHostId = "revoked";
  view();
  await screen.findByText("Mobile UI");
  expect(mock.subscribe).not.toHaveBeenCalled();
  expect(screen.getByText("No device selected.")).toBeTruthy();
});

it("releases the stream when Work is hidden and preserves Work tab selection", async () => {
  view();
  await screen.findByText("checkout");
  useMobileNavigation.getState().setTab("search");
  await waitFor(() => expect(mock.close).toHaveBeenCalledTimes(1));
  expect(useMobileNavigation.getState().tab).toBe("work");
});
