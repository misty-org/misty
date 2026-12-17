import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { useHostsStore } from "@/features/account/devices/remote_control";
import { InspectorComputers, KeepAwakeStatus, MachinesStatus } from "./ConnectionStatus";

const mocks = vi.hoisted(() => ({
  devices: vi.fn(),
  deviceId: vi.fn(),
  account: "alice",
  signedIn: false,
  connected: true,
  settings: vi.fn(),
  save: vi.fn(),
  invoke: vi.fn(),
  open: vi.fn(),
  listen: vi.fn(),
}));

vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => true }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: mocks.listen }));
vi.mock("@/features/agents/runs/invocations/api", () => ({
  aiSurfaceAPI: { settings: mocks.settings, updateKeepAwake: mocks.save },
}));
vi.mock("@/features/agents", async () => ({
  ...(await import("@/features/agents/runs/jobs/keep_awake")),
  thisComputerDeviceId: mocks.deviceId,
}));
vi.mock("@/api/deployment/api", () => ({
  resolveAPIBase: async () => "https://api.misty.test/v1",
}));
vi.mock("@/features/account/api/api", () => ({ accountAPI: { devices: mocks.devices } }));
vi.mock("@/features/account", async () => ({
  ...(await import("@/features/account/devices/remote_control")),
  useUserStore: (select: (state: unknown) => unknown) =>
    select({ accountId: mocks.account, me: mocks.signedIn ? { id: mocks.account } : undefined }),
  LiveHostDialog: ({ hostId }: { hostId: string }) => <span>Inspect {hostId}</span>,
}));
vi.mock("@/features/spaces", () => ({
  useSpacesConnection: (select: (state: unknown) => unknown) =>
    select({ state: mocks.connected ? "connected" : "off" }),
}));
vi.mock("@/features/settings", () => ({ openSettings: mocks.open }));

const device = (id: string, extra = {}) => ({
  id,
  name: id,
  online: true,
  remote_control: true,
  platform: "macos",
  is_main: false,
  ...extra,
});
const idle = { active: false, manual: false, until: null };
beforeEach(() => {
  vi.clearAllMocks();
  mocks.account = "alice";
  mocks.signedIn = false;
  mocks.connected = true;
  mocks.settings.mockResolvedValue({ settings: { keep_awake_for_agents: true } });
  mocks.save.mockImplementation(async (value: boolean) => ({
    settings: { keep_awake_for_agents: value },
  }));
  mocks.listen.mockResolvedValue(() => {});
  mocks.invoke.mockResolvedValue(idle);
  useHostsStore.getState().reset();
  mocks.deviceId.mockResolvedValue("local");
  mocks.devices.mockResolvedValue({
    devices: [
      device("LOCAL"),
      device("Phone", { platform: "ios" }),
      device("Studio", { platform: "windows" }),
      device("Laptop", { online: false }),
      device("Mini", { remote_control: false }),
    ],
  });
});
afterEach(cleanup);

describe("Keep awake", () => {
  it("requests a native timer without changing the agent preference and reflects expiry", async () => {
    render(
      <TooltipProvider>
        <KeepAwakeStatus />
      </TooltipProvider>,
    );
    fireEvent.pointerDown(
      await screen.findByRole("button", { name: "Keep computer awake, Idle" }),
      { button: 0, ctrlKey: false },
    );
    const timed = await screen.findByText("For 1 hour");
    mocks.invoke.mockImplementation(async (_cmd: string, args: { manual?: string }) =>
      args.manual === "hour" ? { active: true, manual: true, until: Date.now() + 3600000 } : idle,
    );
    fireEvent.click(timed);
    expect(
      (await screen.findByRole("button", { name: /Keep computer awake, Until/ })).getAttribute(
        "aria-pressed",
      ),
    ).toBe("true");
    expect(mocks.invoke).toHaveBeenCalledWith("power_keep_awake", { manual: "hour" });
    expect(mocks.save).not.toHaveBeenCalled();
    act(() => mocks.listen.mock.calls[0]![1]({ payload: idle }));
    expect(screen.getByRole("button", { name: "Keep computer awake, Idle" })).toBeTruthy();
  });
  it("persists automatic sleep behavior and releases any manual override", async () => {
    render(
      <TooltipProvider>
        <KeepAwakeStatus />
      </TooltipProvider>,
    );
    fireEvent.pointerDown(await screen.findByRole("button", { name: /Keep computer awake/ }), {
      button: 0,
      ctrlKey: false,
    });
    fireEvent.click(await screen.findByText("Allow normal sleep"));
    expect(await screen.findByRole("button", { name: "Keep computer awake, Off" })).toBeTruthy();
    expect(mocks.save).toHaveBeenCalledWith(false);
    expect(mocks.invoke).toHaveBeenCalledWith("power_keep_awake", { manual: "stop" });
  });
});

describe("Computers", () => {
  it("requires a signed-in identity to show the inspector even with a cached account ID", () => {
    render(<InspectorComputers onClose={vi.fn()} />);
    expect(screen.getByText("Sign in to see your paired computers.")).toBeTruthy();
    expect(mocks.devices).not.toHaveBeenCalled();
  });
  it("shows verified computers inline and leaves inspection and management to explicit user actions", async () => {
    mocks.signedIn = true;
    const close = vi.fn();
    render(
      <TooltipProvider>
        <InspectorComputers onClose={close} />
      </TooltipProvider>,
    );
    expect(await screen.findByText("1 connected")).toBeTruthy();
    expect(screen.queryByText("Inspect Studio")).toBeNull();
    expect(screen.queryByText("LOCAL")).toBeNull();
    expect(screen.queryByText("Phone")).toBeNull();
    fireEvent.click(screen.getByText("Laptop"));
    fireEvent.click(screen.getByText("Mini"));
    expect(screen.queryByText(/^Inspect /)).toBeNull();
    fireEvent.click(screen.getByText("Studio"));
    expect(screen.getByText("Inspect Studio")).toBeTruthy();
    expect(close).not.toHaveBeenCalled();
    fireEvent.click(screen.getByText("Manage computers"));
    expect(close).toHaveBeenCalledOnce();
    expect(mocks.open).toHaveBeenCalledWith("sessions");
    expect(mocks.invoke).not.toHaveBeenCalled();
  });
  const show = () =>
    render(
      <TooltipProvider>
        <MachinesStatus />
      </TooltipProvider>,
    );
  it("counts only other reachable computers and drops inspection on revoked access", async () => {
    show();
    fireEvent.click(await screen.findByRole("button", { name: "Computers, 1 connected" }));
    expect(screen.queryByText("LOCAL")).toBeNull();
    expect(screen.queryByText("Phone")).toBeNull();
    expect(screen.getByText("Remote control off")).toBeTruthy();
    expect(screen.getByText("Offline")).toBeTruthy();
    fireEvent.click(screen.getByText("Studio"));
    expect(screen.getByText("Inspect Studio")).toBeTruthy();
    act(() => useHostsStore.getState().applyPresence("Studio", true, false));
    expect(screen.getByRole("button", { name: "Computers, 0 connected" })).toBeTruthy();
    expect(screen.queryByText("Inspect Studio")).toBeNull();
    act(() => useHostsStore.getState().applyPresence("Studio", true, true));
    expect(screen.queryByText("Inspect Studio")).toBeNull();
  });
  it("opens the real device management settings section without starting a session", async () => {
    show();
    fireEvent.click(await screen.findByRole("button", { name: "Computers, 1 connected" }));
    fireEvent.click(screen.getByText("Manage computers"));
    expect(mocks.open).toHaveBeenCalledWith("sessions");
    expect(mocks.invoke).not.toHaveBeenCalled();
  });
  it("does not fetch devices for a signed-out user", () => {
    mocks.account = "";
    show();
    expect(screen.queryByRole("button")).toBeNull();
    expect(mocks.devices).not.toHaveBeenCalled();
  });
  it("ignores an in-flight list from an account that has signed out", async () => {
    let finish!: (value: unknown) => void;
    mocks.devices.mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finish = resolve;
        }),
    );
    const request = useHostsStore.getState().load();
    useHostsStore.getState().reset();
    finish({ devices: [device("old")] });
    await request;
    expect(useHostsStore.getState().devices).toEqual([]);
  });
});
