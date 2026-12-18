import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { FormFactorProvider, StackNavigator, TooltipProvider } from "@misty/ui";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { AccountDeviceRow } from "@/features/account/api/account_types";

const mocks = vi.hoisted(() => ({
  devices: [] as AccountDeviceRow[],
  activeHostId: "",
  loaded: false,
  error: "",
  load: vi.fn(),
  makeMain: vi.fn(),
  setActiveHost: vi.fn(),
  installRemoteControlRealtime: vi.fn(),
  sendHostRequest: vi.fn(),
  hostSubscribe: vi.fn(),
  hostOpenTerminal: vi.fn(),
  hostStopTurn: vi.fn(),
  hostAnswerApproval: vi.fn(),
}));

vi.mock("@/features/account", () => ({
  computerDevicesOf: (devices: AccountDeviceRow[]) =>
    devices.filter((d) => {
      const platform = d.platform.toLowerCase();
      return platform === "macos" || platform === "windows";
    }),
  installRemoteControlRealtime: mocks.installRemoteControlRealtime,
  sendHostRequest: mocks.sendHostRequest,
  hostSubscribe: mocks.hostSubscribe,
  hostOpenTerminal: mocks.hostOpenTerminal,
  hostStopTurn: mocks.hostStopTurn,
  hostAnswerApproval: mocks.hostAnswerApproval,
  useHostsStore: (
    pick: (state: {
      devices: AccountDeviceRow[];
      activeHostId: string;
      loaded: boolean;
      error: string;
      load: typeof mocks.load;
      makeMain: typeof mocks.makeMain;
      setActiveHost: typeof mocks.setActiveHost;
    }) => unknown,
  ) =>
    pick({
      devices: mocks.devices,
      activeHostId: mocks.activeHostId,
      loaded: mocks.loaded,
      error: mocks.error,
      load: mocks.load,
      makeMain: mocks.makeMain,
      setActiveHost: mocks.setActiveHost,
    }),
}));

const { ComputersScreen } = await import("./ComputersScreen");

function renderComputers() {
  return render(
    <FormFactorProvider value="touch">
      <TooltipProvider shortcutHints={false}>
        <StackNavigator
          label="Devices"
          initialRoutes={[
            { key: "computers", title: "Devices", render: () => <ComputersScreen /> },
          ]}
        />
      </TooltipProvider>
    </FormFactorProvider>,
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  mocks.devices = [];
  mocks.loaded = false;
  mocks.error = "";
  mocks.load.mockResolvedValue([]);
  mocks.makeMain.mockResolvedValue(undefined);
  mocks.sendHostRequest.mockResolvedValue({
    remote_control: true,
    running: 2,
    waiting: 1,
    terminals: 3,
    engines: 4,
  });
  mocks.hostSubscribe.mockRejectedValue(new Error("fallback"));
});

afterEach(() => {
  cleanup();
});

describe("ComputersScreen", () => {
  it("loads devices on mount and shows loading state before loaded", () => {
    renderComputers();

    expect(mocks.installRemoteControlRealtime).toHaveBeenCalledTimes(1);
    expect(mocks.load).toHaveBeenCalledTimes(1);
    expect(screen.queryByText("No devices signed in")).toBeNull();
    expect(screen.queryByText("Your devices")).toBeNull();
  });

  it("shows error state when loading fails and retries on Try again", () => {
    mocks.loaded = false;
    mocks.error = "Unable to reach server";

    renderComputers();

    expect(screen.getByText("Unable to reach server")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    expect(mocks.load).toHaveBeenCalledTimes(2);
  });

  it("shows empty state when no computers are signed in", () => {
    mocks.loaded = true;
    mocks.devices = [
      {
        id: "phone-1",
        name: "iPhone",
        platform: "ios",
        is_main: false,
        online: true,
        remote_control: false,
      } as AccountDeviceRow,
    ];

    renderComputers();

    expect(screen.getByText("No devices signed in")).toBeTruthy();
  });

  it("renders signed-in computers and refreshes via the header button", () => {
    mocks.loaded = true;
    mocks.devices = [
      {
        id: "mac-1",
        name: "Studio Mac",
        platform: "macos",
        is_main: true,
        online: true,
        remote_control: true,
      } as AccountDeviceRow,
      {
        id: "win-1",
        name: "Desk PC",
        platform: "windows",
        is_main: false,
        online: false,
        remote_control: true,
      } as AccountDeviceRow,
    ];

    renderComputers();

    expect(screen.getByText("Your devices")).toBeTruthy();
    expect(screen.getByText("Studio Mac")).toBeTruthy();
    expect(screen.getByText("Main, Online")).toBeTruthy();
    expect(screen.getByText("Desk PC")).toBeTruthy();
    expect(screen.getByText("Asleep")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Refresh devices" }));
    expect(mocks.load).toHaveBeenCalledTimes(2);
  });

  it("pushes ComputerDetailScreen on tap and supports Refresh live status and Make main computer", async () => {
    mocks.loaded = true;
    mocks.devices = [
      {
        id: "mac-2",
        name: "WorkBook",
        platform: "macos",
        is_main: false,
        online: true,
        remote_control: true,
      } as AccountDeviceRow,
    ];

    renderComputers();

    fireEvent.click(screen.getByText("WorkBook"));

    expect(await screen.findByText("Running agents")).toBeTruthy();
    expect(screen.getByText("2")).toBeTruthy();
    expect(mocks.sendHostRequest).toHaveBeenCalledWith("mac-2", "status.get", {});

    fireEvent.click(screen.getByRole("button", { name: "Refresh live status" }));
    await waitFor(() => {
      expect(mocks.sendHostRequest).toHaveBeenCalledTimes(2);
    });

    fireEvent.click(screen.getByRole("button", { name: "Make main device" }));
    await waitFor(() => {
      expect(mocks.makeMain).toHaveBeenCalledWith("mac-2");
    });
  });
});
