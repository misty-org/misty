import "@/setup/settings_sections";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { settingsAreaEntry, settingsPage } from "@/features/settings/SettingsRegistry";
import { searchSettings, type SettingsContentProps } from "@/features/settings";
import { useRemoteDevicesStore } from "@/features/account/devices/remote_control";
import { ConnectionsSection, AccessSection } from "./ConnectionsSection";

const device = {
  id: "host",
  name: "Studio",
  platform: "macos",
  is_main: true,
  online: true,
  remote_control: true,
};
const test = vi.hoisted(() => ({
  space: null as string | null,
  account: "alice",
  profile: "desk",
  open: vi.fn(),
  inventory: vi.fn(),
  devices: vi.fn(),
  local: vi.fn(),
}));
vi.mock("@/shared/platform/tauri", async (orig) => ({
  ...(await orig<object>()),
  hasTauriInternals: () => true,
}));
vi.mock("@/features/account/api/api", () => ({ accountAPI: { devices: test.devices } }));
vi.mock("@/features/app-windows", async (orig) => {
  const profile = () => ({ profile: { id: test.profile }, windowId: "win" });
  return {
    ...(await orig<object>()),
    useSpaceWindowStore: () => test.space,
    spaceWindow: () => ({ spaceId: test.space }),
    useProfileWindowStore: Object.assign(profile, { getState: profile }),
  };
});
vi.mock("@/features/account", async () => ({
  ...(await import("@/features/account/devices/remote_control")),
  ...(await import("@/features/account/settings/ComputersSection")),
  useUserStore: () => test.account,
  RemoteAccessRows: () => <div>Control log</div>,
  SessionsSection: ({ filterByDevice }: { filterByDevice?: boolean }) =>
    filterByDevice ? <div>Filter sessions</div> : null,
  ServerSection: () => <div>Misty server</div>,
  hostTransport: () => ({ request: test.inventory }),
}));
vi.mock("@/features/agents", async () => ({
  ...(await import("@/features/agents/context-panel/terminal/TerminalConnectionCheck")),
  useAgentAccountId: () => test.account,
  thisComputerDeviceId: test.local,
}));
vi.mock("@/features/agents/personal/use_agents_store", () => ({
  thisComputerDeviceId: test.local,
}));
vi.mock("@/features/agents/personal/agent_account", () => ({
  agentAccountId: () => test.account,
  isSignedIn: () => !!test.account,
}));
const settings = { onOpenResource: test.open } as unknown as SettingsContentProps;
const view = () => <ConnectionsSection {...settings} />;
const check = () => screen.findByRole("button", { name: "Check terminal on Studio" });
const probe = { scope: "personal", folders: ["/sensitive"], terminals: [], herdr: true };

beforeEach(() => {
  vi.resetAllMocks();
  test.account = "alice";
  test.space = null;
  test.profile = "desk";
  test.devices.mockResolvedValue({
    devices: [
      device,
      { ...device, id: "viewer", name: "Self" },
      { ...device, id: "disabled", name: "Disabled", remote_control: false },
      { ...device, id: "phone", name: "Phone", platform: "ios" },
      { ...device, id: "offline", name: "Offline", online: false },
    ],
  });
  test.local.mockResolvedValue("VIEWER");
  test.inventory.mockResolvedValue(probe);
});
afterEach(() => {
  cleanup();
  useRemoteDevicesStore.getState().reset();
});

it("keeps Security → Sessions, and exposes scoped access plus MCP in Access", () => {
  expect(settingsPage("sessions")?.area).toBe("security");
  expect(settingsAreaEntry("connections")?.id).toBe("connections");
  expect(settingsAreaEntry("access")?.id).toBe("access");
  expect(searchSettings("terminal readiness").some((r) => r.page === "connections")).toBe(true);
  render(<AccessSection>Agent grants</AccessSection>);
  expect(screen.getByText("Filter sessions")).toBeTruthy();
  expect(screen.getByText("Agent grants")).toBeTruthy();
  expect(screen.getByText("Control log")).toBeTruthy();
  expect(test.inventory).not.toHaveBeenCalled();
});

it("checks only an eligible second computer explicitly, never opening a shell or rendering private paths", async () => {
  render(view());
  const start = await check();
  expect(screen.getAllByRole("button", { name: /Check terminal on/ })).toHaveLength(1);
  expect(test.inventory).not.toHaveBeenCalled();
  fireEvent.click(start);
  await screen.findByText("Authenticated connection");
  expect(test.inventory).toHaveBeenCalledExactlyOnceWith("host", "terminal.list", {
    scope: "personal",
  });
  expect(document.body.textContent).not.toContain("/sensitive");
  expect(test.open).not.toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Open Terminal" }));
  expect(test.open).toHaveBeenCalledExactlyOnceWith("/home/terminal");
  expect(test.inventory).toHaveBeenCalledTimes(1);
});

it("drops an old response and disables the check when changing from Personal to a Space", async () => {
  let finish!: (data: unknown) => void;
  test.inventory.mockReturnValueOnce(
    new Promise((resolve) => {
      finish = resolve;
    }),
  );
  const { rerender } = render(view());
  fireEvent.click(await check());
  await waitFor(() => expect(test.inventory).toHaveBeenCalledOnce());
  test.space = "shared";
  rerender(view());
  await act(async () => finish(probe));
  expect(screen.queryByText("Connected")).toBeNull();
  expect(screen.queryByRole("button", { name: /Check terminal on/ })).toBeNull();
  expect(test.open).not.toHaveBeenCalled();
});

it("rejects an unscoped legacy inventory, clears it after cancellation and drops a revoked connection", async () => {
  test.inventory.mockResolvedValueOnce({ ...probe, scope: undefined });
  render(view());
  fireEvent.click(await check());
  fireEvent.click(await screen.findByRole("button", { name: "Try again" }));
  await screen.findByText("Connected");
  act(() => useRemoteDevicesStore.getState().applyPresence("host", true, false));
  expect(screen.queryByText("Connected")).toBeNull();
  expect(screen.queryByRole("button", { name: /Check terminal on/ })).toBeNull();
  expect(test.open).not.toHaveBeenCalled();
});
