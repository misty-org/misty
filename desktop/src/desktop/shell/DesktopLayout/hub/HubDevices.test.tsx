import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useRemoteDevicesStore } from "@/features/account/devices/remote_control";
import { HubDevices } from "./HubDevices";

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
  ThisComputerSection: () => <div>Control log</div>,
  DeviceTrustSection: () => <div>Confirm devices</div>,
  AccountRecoverySection: () => <div>Recover the account</div>,
  openDeviceApproval: vi.fn(),
  hostTransport: () => ({ request: test.inventory }),
}));
vi.mock("@/features/devices/hub", () => ({ DeviceHubSection: () => <div>Simulator list</div> }));
vi.mock("@/desktop/shell/DesktopLayout/account/MobilePairingSection", () => ({
  MobilePairingSection: () => <div>Pairing codes</div>,
}));
vi.mock("@/desktop/shell/DesktopLayout/build-page/HostPicker", () => ({
  HostPickerDialog: () => null,
}));
vi.mock("@misty/work/host/host_requests", async (original) => ({
  ...(await original<object>()),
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
const view = () => <HubDevices />;
const check = () => screen.findByRole("button", { name: "Check terminal on Studio" });
const probe = { scope: "personal", folders: ["/sensitive"], terminals: [] };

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

it("has every device, who may reach this one, phones and simulators in one place", async () => {
  render(view());
  for (const text of [
    "Control log",
    "Confirm devices",
    "Recover the account",
    "Pairing codes",
    "Simulator list",
  ])
    expect(screen.getByText(text)).toBeTruthy();
  expect(await screen.findByText("Studio")).toBeTruthy();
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
  expect(screen.queryByRole("button", { name: "Open Terminal" })).toBeNull();
  expect(test.inventory).toHaveBeenCalledTimes(1);
});

it("keeps terminal check working when a Space is open and drops an old response when changing profile", async () => {
  test.space = "shared";
  let finish!: (data: unknown) => void;
  test.inventory.mockReturnValueOnce(
    new Promise((resolve) => {
      finish = resolve;
    }),
  );
  const { rerender } = render(view());
  fireEvent.click(await check());
  await waitFor(() => expect(test.inventory).toHaveBeenCalledOnce());
  test.profile = "other";
  rerender(view());
  await act(async () => finish(probe));
  expect(screen.queryByText("Connected")).toBeNull();
  expect(await check()).toBeTruthy();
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
});
