import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { SimulatorSection } from "./DeviceHubSection";
import type { SimulatorDevice } from "@features/account/devices-ui/api/simulatorsApi";

const host = vi.hoisted(() => ({
  invoke: vi.fn(),
}));
vi.mock("@api/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@api/client/session", () => ({
  apiSessionInvalidEvent: "test-invalid",
  readAPIAccountId: () => "me",
  readAPISessionGeneration: () => 1,
  isAPISessionTransitioning: () => false,
}));
vi.mock("@app/windows", () => ({
  currentWindowId: () => "w",
  currentProfile: () => ({ id: "p" }),
  spaceWindow: () => ({ key: "home" }),
  onSpaceWindowSwitch: () => () => {},
  useProfileWindowStore: { subscribe: () => () => {} },
}));
vi.mock("./SimulatorSettingsDrawer", () => ({ SimulatorExtraControlsBar: () => null }));
vi.mock("@shared/platform/tauri", () => ({ hasTauriInternals: () => true }));

const iosWithoutServeSim: SimulatorDevice = {
  id: "1AC979CB-8AB3-43F8-8348-60101F258309",
  name: "iPhone 17 Pro",
  platform: "ios_simulator",
  state: "booted",
  runtime: "com.apple.CoreSimulator.SimRuntime.iOS-26-5",
  supportsTouch: false,
  supportsNavigation: false,
  supportsFramePreview: true,
  serveSimInstalled: false,
};

const iosWithServeSim: SimulatorDevice = {
  ...iosWithoutServeSim,
  supportsTouch: true,
  supportsNavigation: true,
  serveSimInstalled: true,
};

beforeEach(() => {
  host.invoke.mockReset();
});
afterEach(cleanup);

it("offers serve-sim install when missing, refreshes devices, and hides once installed", async () => {
  host.invoke.mockResolvedValueOnce([iosWithoutServeSim]);
  render(
    <SimulatorSection simulator={{ workspaceName: "Mobile", active: true, onReturn: vi.fn() }} />,
  );
  fireEvent.click(screen.getByRole("button", { name: "Find simulators" }));
  fireEvent.click(await screen.findByRole("button", { name: "Open iPhone 17 Pro" }));

  const install = screen.getByRole("button", { name: "Install serve-sim" });
  host.invoke
    .mockResolvedValueOnce("serve-sim 0.1.50 installed.")
    .mockResolvedValueOnce([iosWithServeSim]);
  fireEvent.click(install);

  await screen.findByText("serve-sim 0.1.50 installed.");
  await waitFor(() =>
    expect(screen.queryByRole("button", { name: "Install serve-sim" })).toBeNull(),
  );
  expect(host.invoke.mock.calls).toEqual([
    ["devices_simulators_list"],
    ["devices_install_serve_sim"],
    ["devices_simulators_list"],
  ]);
  expect(screen.getByRole("button", { name: "Home" })).toBeTruthy();
});
