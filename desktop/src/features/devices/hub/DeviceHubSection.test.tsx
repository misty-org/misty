import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { DeviceHubSection, SimulatorSection } from "./DeviceHubSection";
import type { SimulatorDevice } from "@/features/devices/api/simulators_api";
import { checkedAction, deviceRow, localTargets } from "./device_controls";

const host = vi.hoisted(() => ({
  available: true,
  account: "me",
  generation: 2,
  space: "home",
  invoke: vi.fn(),
  leave: () => {},
}));
vi.mock("@/native/invoke", () => ({ invoke: host.invoke }));
vi.mock("@/api/client/session", () => ({
  apiSessionInvalidEvent: "test-invalid",
  readAPIAccountId: () => host.account,
  readAPISessionGeneration: () => host.generation,
  isAPISessionTransitioning: () => false,
}));
vi.mock("@/features/app-windows", () => ({
  currentWindowId: () => "w",
  currentProfile: () => ({ id: "p" }),
  spaceWindow: () => ({ key: host.space }),
  onSpaceWindowSwitch: (listener: () => void) => {
    host.leave = listener;
    return () => {
      host.leave = () => {};
    };
  },
  useProfileWindowStore: { subscribe: () => () => {} },
}));
vi.mock("./SimulatorSettingsDrawer", () => ({ SimulatorExtraControlsBar: () => null }));
vi.mock("@/shared/platform/tauri", () => ({ hasTauriInternals: () => host.available }));

const sim: SimulatorDevice = {
  id: "A-1",
  name: "iPhone 16",
  platform: "ios_simulator",
  state: "shutdown",
  runtime: "com.apple.CoreSimulator.SimRuntime.iOS-18-2",
  supportsTouch: true,
};
const android: SimulatorDevice = {
  id: "emulator-5554",
  name: "Pixel 9",
  platform: "android_emulator",
  state: "booted",
  runtime: "android",
  supportsTouch: true,
};
const phone: SimulatorDevice = {
  id: "B-2",
  name: "Phone",
  platform: "ios_physical",
  state: "booted",
  runtime: "iOS 18.1",
  supportsTouch: false,
};
const button = (name: string) => screen.getByRole("button", { name });
const click = (name: string) => fireEvent.click(button(name));
const call = (device: SimulatorDevice, action: string, value: string | null = null) => [
  "devices_simulator_action",
  { platform: device.platform, deviceId: device.id, action, value },
];
beforeEach(() => {
  Object.assign(host, { available: true, account: "me", generation: 2, space: "home" });
  host.invoke.mockReset();
});
afterEach(cleanup);
async function list(devices = [sim, phone, android]) {
  host.invoke.mockResolvedValueOnce(devices);
  render(<DeviceHubSection />);
  expect(host.invoke).not.toHaveBeenCalled();
  click("Find devices");
  await screen.findByRole("button", { name: "Refresh devices" });
  expect(host.invoke).toHaveBeenCalledExactlyOnceWith("devices_simulators_list");
}
it("shows only local devices with explicit discovery and starts only on request", async () => {
  await list();
  expect(screen.getByText("iOS 18.2 simulator")).toBeTruthy();
  fireEvent.change(screen.getByLabelText("Search devices"), { target: { value: "pixel" } });
  expect(screen.queryByText("iPhone 16")).toBeNull();
  fireEvent.change(screen.getByLabelText("Search devices"), { target: { value: "" } });
  host.invoke.mockResolvedValueOnce("").mockResolvedValueOnce([{ ...sim, state: "booted" }]);
  click("Start iPhone 16");
  await screen.findByText("iPhone 16 started.");
  expect(host.invoke.mock.calls).toEqual([
    ["devices_simulators_list"],
    call(sim, "boot"),
    ["devices_simulators_list"],
  ]);
  expect(screen.getByText(/no live video stream/)).toBeTruthy();
});
it("opens without capturing and limits physical phone controls", async () => {
  await list();
  click("Open Phone");
  expect(screen.getByText("Touch input unavailable")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Stop Phone" })).toBeNull();
  expect(host.invoke).toHaveBeenCalledOnce();
  host.invoke.mockResolvedValueOnce("/tmp/test.png");
  click("Save screenshot on this computer");
  await screen.findByText("/tmp/test.png");
  expect(host.invoke.mock.calls[1]).toEqual(call(phone, "screenshot"));
  click("Back to devices");
  expect(screen.queryByText("/tmp/test.png")).toBeNull();
});
it("validates URLs and sends only explicit commands to the selected target", async () => {
  await list();
  click("Open Pixel 9");
  fireEvent.change(screen.getByLabelText("Web address"), { target: { value: "file:///private" } });
  click("Open URL");
  await screen.findByRole("alert");
  expect(host.invoke).toHaveBeenCalledOnce();
  host.invoke.mockResolvedValueOnce("").mockResolvedValueOnce("").mockResolvedValueOnce("");
  fireEvent.change(screen.getByLabelText("Web address"), {
    target: { value: "https://example.com" },
  });
  click("Open URL");
  await screen.findByText("Link sent to the device.");
  fireEvent.change(screen.getByLabelText("Package name"), { target: { value: "com.example.app" } });
  click("Launch app");
  await screen.findByText("App launch requested.");
  fireEvent.change(screen.getByLabelText("Tap coordinates"), { target: { value: "150, 300" } });
  click("Tap");
  await screen.findByText("Tap sent.");
  expect(host.invoke.mock.calls.slice(1)).toEqual([
    call(android, "open_url", "https://example.com/"),
    call(android, "launch_app", "com.example.app"),
    call(android, "tap", "150,300"),
  ]);
});
it("never powers off without confirmation and rescans after a confirmed stop", async () => {
  await list();
  click("Stop Pixel 9");
  click("Cancel");
  expect(host.invoke).toHaveBeenCalledOnce();
  host.invoke.mockResolvedValueOnce("").mockResolvedValueOnce([]);
  click("Stop Pixel 9");
  click("Stop");
  await screen.findByText("Stop requested.");
  expect(host.invoke.mock.calls.slice(1)).toEqual([
    call(android, "shutdown"),
    ["devices_simulators_list"],
  ]);
});
it("rejects unsupported hosts, unavailable targets and stale gesture providers", () => {
  host.available = false;
  render(<DeviceHubSection />);
  expect(screen.getByText("Local devices unavailable")).toBeTruthy();
  expect(host.invoke).not.toHaveBeenCalled();
  expect(
    localTargets([
      { ...sim, hostDeviceId: "remote" },
      { ...sim, id: "--help" },
    ]).size,
  ).toBe(0);
  expect(deviceRow({ ...sim, supportsTouch: undefined }).touch).toBe("none");
  expect(() => checkedAction(phone, "shutdown")).toThrow(/physical/);
  expect(() => checkedAction(phone, "tap", "10,20")).toThrow(/Physical iOS/);
  expect(() => checkedAction(sim, "screenshot")).toThrow(/running/);
  expect(() => checkedAction(android, "open_url", "https://user:password@example.com")).toThrow(
    /credentials/,
  );
  expect(() => checkedAction(android, "launch_app", "--help")).toThrow(/identifier/);
  expect(() => checkedAction(android, "swipe", "2,4")).toThrow(/four/);
});
it("shows the native rejection and allows retrying with an empty inventory", async () => {
  host.invoke.mockRejectedValueOnce("Install Xcode to use simctl.").mockResolvedValueOnce([]);
  render(<DeviceHubSection />);
  click("Find devices");
  expect((await screen.findByRole("alert")).textContent).toBe("Install Xcode to use simctl.");
  click("Find devices");
  await screen.findByText(/No devices found/);
});
it("discards pending snapshots across Space changes", async () => {
  await list();
  click("Open Pixel 9");
  let complete!: (value: string) => void;
  host.invoke.mockImplementationOnce(
    () =>
      new Promise<string>((resolve) => {
        complete = resolve;
      }),
  );
  click("Show snapshot");
  expect(host.invoke.mock.calls[1]).toEqual(call(android, "live_screenshot"));
  act(() => {
    host.space = "other";
    host.leave();
  });
  await act(async () => complete("data:image/png;base64,AQID"));
  expect(screen.queryByAltText("Snapshot of Pixel 9")).toBeNull();
  expect(button("Find devices")).toBeTruthy();
});
it("requires an explicit capture and never polls the screen", async () => {
  await list();
  click("Open Pixel 9");
  host.invoke.mockResolvedValueOnce("data:image/png;base64,AQID");
  click("Show snapshot");
  await waitFor(() => expect(screen.getByAltText("Snapshot of Pixel 9")).toBeTruthy());
  expect(host.invoke.mock.calls.slice(1)).toEqual([call(android, "live_screenshot")]);
  click("Clear snapshot");
  expect(screen.queryByAltText("Snapshot of Pixel 9")).toBeNull();
});

it("drops stale controls after a failed rediscovery", async () => {
  await list();
  host.invoke.mockRejectedValueOnce("Simulator bridge disconnected");
  click("Refresh devices");
  await screen.findByText("Simulator bridge disconnected");
  expect(screen.queryByRole("button", { name: "Open Pixel 9" })).toBeNull();
  expect(button("Find devices")).toBeTruthy();
});

it("reports missing iOS gesture support and real tool errors", async () => {
  await list([{ ...sim, state: "booted", supportsTouch: false }]);
  click("Open iPhone 16");
  expect(screen.getByText(/Install serve-sim/)).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Tap" })).toBeNull();
  host.invoke.mockRejectedValueOnce("simctl failed to capture the frame");
  click("Show snapshot");
  await screen.findByText("simctl failed to capture the frame");
  expect(button("Show snapshot")).toBeTruthy();
});

it("keeps transitions visible without offering power or touch commands", async () => {
  await list([
    { ...sim, state: "booting" },
    { ...phone, state: "disconnected" },
    { ...android, state: "unauthorized" },
  ]);
  for (const status of ["Starting", "Disconnected", "Authorize on phone"])
    expect(screen.getByText(status)).toBeTruthy();
  expect(screen.queryByRole("button", { name: /^(Open|Start|Stop) / })).toBeNull();
  expect(host.invoke).toHaveBeenCalledOnce();
});

const simulator = { workspaceName: "Web", active: true, onReturn: vi.fn() };
async function openSimulator(target = android) {
  host.invoke.mockResolvedValueOnce([
    sim,
    phone,
    target,
    { ...sim, id: "other", name: "Remote", hostDeviceId: "other" },
  ]);
  const view = render(<SimulatorSection simulator={simulator} />);
  expect(host.invoke).not.toHaveBeenCalled();
  click("Find simulators");
  await screen.findByRole("button", { name: "Open Pixel 9" });
  expect(screen.queryByText("Remote")).toBeNull();
  expect(screen.queryByText("Phone")).toBeNull();
  expect(host.invoke).toHaveBeenCalledExactlyOnceWith("devices_simulators_list");
  click("Open Pixel 9");
  return view;
}

it("opens the Workbench simulator without starting a preview and routes explicit controls to the selected local emulator", async () => {
  await openSimulator();
  expect(host.invoke).toHaveBeenCalledOnce();
  click("Device controls");
  fireEvent.change(screen.getByLabelText("Web address"), {
    target: { value: "file:///private/passwords" },
  });
  click("Open URL");
  await screen.findByRole("alert");
  expect(host.invoke).toHaveBeenCalledOnce();
  host.invoke.mockResolvedValueOnce("");
  fireEvent.change(screen.getByLabelText("Package name"), {
    target: { value: "com.example.product" },
  });
  click("Launch app");
  await screen.findByText("App launch requested.");
  expect(host.invoke.mock.calls[1]).toEqual(call(android, "launch_app", "com.example.product"));
  click("Stop Pixel 9");
  click("Cancel");
  expect(host.invoke).toHaveBeenCalledTimes(2);
  click("Change simulator");
  expect(button("Start iPhone 16")).toBeTruthy();
  click("Return to workspace");
  expect(simulator.onReturn).toHaveBeenCalledOnce();
});
it("only schedules the next opted-in frame after completion and pauses on focus loss", async () => {
  const view = await openSimulator();
  let finish!: (image: string) => void;
  host.invoke.mockImplementationOnce(
    () =>
      new Promise<string>((resolve) => {
        finish = resolve;
      }),
  );
  vi.useFakeTimers();
  try {
    click("Start preview");
    await act(async () => vi.advanceTimersByTimeAsync(5000));
    expect(host.invoke.mock.calls.slice(1)).toEqual([call(android, "live_screenshot")]);
    await act(async () => finish("data:image/png;base64,AQID"));
    expect(screen.getByAltText("Snapshot of Pixel 9")).toBeTruthy();
    host.invoke.mockResolvedValueOnce("data:image/png;base64,AQIE");
    await act(async () => vi.advanceTimersByTimeAsync(499));
    expect(host.invoke).toHaveBeenCalledTimes(2);
    await act(async () => vi.advanceTimersByTimeAsync(1));
    expect(host.invoke.mock.calls[2]).toEqual(call(android, "live_screenshot"));
    view.rerender(<SimulatorSection simulator={{ ...simulator, active: false }} />);
    view.rerender(<SimulatorSection simulator={simulator} />);
    await act(async () => vi.advanceTimersByTimeAsync(4000));
    expect(button("Start preview")).toBeTruthy();
    expect(host.invoke).toHaveBeenCalledTimes(3);
    act(() => {
      host.space = "other";
      host.leave();
    });
    expect(screen.queryByAltText("Snapshot of Pixel 9")).toBeNull();
    expect(button("Find simulators")).toBeTruthy();
  } finally {
    vi.useRealTimers();
  }
});
it("stops refresh on a failed capture and never saves a frame implicitly", async () => {
  await openSimulator();
  host.invoke.mockRejectedValueOnce("Emulator disconnected");
  click("Preview simulator");
  await screen.findByText("Emulator disconnected");
  expect(button("Start preview")).toBeTruthy();
  expect(host.invoke.mock.calls.slice(1)).toEqual([call(android, "live_screenshot")]);
});
const emulator = { ...android, supportsNavigation: true };
const iphone = {
  ...sim,
  id: "1AC979CB-8AB3-43F8-8348-60101F258309",
  state: "booted",
  supportsNavigation: true,
};

it("exposes virtual controls only on updated hosts, with no physical, arbitrary or remote targets", async () => {
  await openSimulator();
  expect(screen.queryByRole("button", { name: "Home" })).toBeNull();
  expect(screen.queryByRole("button", { name: "Rotate to landscape" })).toBeNull();
  for (const target of [
    android,
    phone,
    { ...emulator, platform: "android_physical" as const },
    { ...emulator, hostDeviceId: "other" },
    { ...emulator, id: "127.0.0.1:5555" },
    { ...iphone, id: "booted" },
  ]) {
    expect(() => checkedAction(target, "home")).toThrow();
    expect(() => checkedAction(target, "rotate", "portrait")).toThrow();
  }
  expect(() => checkedAction(emulator, "home", "other")).toThrow();
  expect(() => checkedAction(emulator, "rotate", "1; other")).toThrow();
  expect(() => checkedAction(iphone, "rotate", "automatic")).toThrow();
  expect(host.invoke).toHaveBeenCalledOnce();
});

it("pins Home, portrait and landscape to a verified iOS simulator, switching direction only on success", async () => {
  host.invoke.mockResolvedValueOnce([iphone]);
  render(<SimulatorSection simulator={simulator} />);
  click("Find simulators");
  fireEvent.click(await screen.findByRole("button", { name: "Open iPhone 16" }));
  expect(screen.queryByRole("button", { name: "Enable auto-rotate" })).toBeNull();
  host.invoke
    .mockResolvedValueOnce("ok")
    .mockRejectedValueOnce("Rotation unavailable")
    .mockResolvedValueOnce("ok")
    .mockResolvedValueOnce("ok");
  click("Home");
  await screen.findByText("Home button pressed.");
  click("Rotate to landscape");
  await screen.findByText("Rotation unavailable");
  click("Rotate to landscape");
  await screen.findByRole("button", { name: "Rotate to portrait" });
  click("Rotate to portrait");
  await screen.findByRole("button", { name: "Rotate to landscape" });
  expect(host.invoke.mock.calls.slice(1)).toEqual([
    call(iphone, "home"),
    call(iphone, "rotate", "landscape_left"),
    call(iphone, "rotate", "landscape_left"),
    call(iphone, "rotate", "portrait"),
  ]);
});

it("allows a control during preview and ignores the outstanding stale frame", async () => {
  await openSimulator(emulator);
  let finish!: (data: string) => void;
  host.invoke
    .mockImplementationOnce(
      () =>
        new Promise<string>((resolve) => {
          finish = resolve;
        }),
    )
    .mockResolvedValueOnce("ok")
    .mockResolvedValueOnce("ok");
  click("Start preview");
  click("Rotate to landscape");
  await screen.findByText(/Rotation locked/);
  click("Pause preview");
  await act(async () => finish("data:image/png;base64,AQID"));
  expect(screen.queryByAltText("Snapshot of Pixel 9")).toBeNull();
  click("Enable auto-rotate");
  await screen.findByText("Auto-rotate enabled.");
  expect(host.invoke.mock.calls.slice(1)).toEqual([
    call(android, "live_screenshot"),
    call(android, "rotate", "landscape_left"),
    call(android, "rotate", "automatic"),
  ]);
});

it.each(["pause", "blur", "back"])("drops any outstanding image after %s", async (action) => {
  await openSimulator(emulator);
  let finish!: (data: string) => void;
  host.invoke.mockImplementationOnce(
    () =>
      new Promise<string>((resolve) => {
        finish = resolve;
      }),
  );
  click("Start preview");
  if (action === "pause") click("Pause preview");
  else if (action === "blur") fireEvent.blur(window);
  else click("Change simulator");
  await act(async () => finish("data:image/png;base64,AQID"));
  expect(screen.queryByAltText("Snapshot of Pixel 9")).toBeNull();
  expect(host.invoke.mock.calls.slice(1)).toEqual([call(android, "live_screenshot")]);
});

it.each(["pause", "change", "account", "space", "blur", "unmount"])(
  "stops the exact live transport on %s and ignores a late startup reply",
  async (leave) => {
    vi.stubGlobal("VideoDecoder", class {});
    vi.stubGlobal("EncodedVideoChunk", class {});
    try {
      const view = await openSimulator({ ...android, transportId: 42 });
      let ready!: (header: ArrayBuffer) => void;
      host.invoke
        .mockImplementationOnce(
          () =>
            new Promise<ArrayBuffer>((resolve) => {
              ready = resolve;
            }),
        )
        .mockResolvedValueOnce(undefined);
      expect(host.invoke).toHaveBeenCalledOnce();
      click("Start preview");
      const args = host.invoke.mock.calls[1][1];
      expect(host.invoke).toHaveBeenLastCalledWith("devices_simulator_stream", {
        transportId: 42,
        deviceId: android.id,
        start: true,
        streamId: expect.any(String),
      });
      if (leave === "pause") click("Pause preview");
      if (leave === "change") click("Change simulator");
      if (leave === "account")
        act(() => {
          host.generation++;
          window.dispatchEvent(new Event("test-invalid"));
        });
      if (leave === "space") act(() => host.leave());
      if (leave === "blur") fireEvent.blur(window);
      if (leave === "unmount") view.unmount();
      await act(async () => ready(new ArrayBuffer(8)));
      expect(host.invoke).toHaveBeenCalledTimes(3);
      expect(host.invoke).toHaveBeenLastCalledWith("devices_simulator_stream_stop", {
        streamId: args.streamId,
      });
    } finally {
      vi.unstubAllGlobals();
    }
  },
);

it("keeps a decoder-less preview on the discovered transport", async () => {
  vi.stubGlobal("VideoDecoder", undefined);
  try {
    await openSimulator({ ...android, transportId: 42 });
    host.invoke.mockResolvedValueOnce("data:image/png;base64,AQID");
    click("Start preview");
    await screen.findByAltText("Snapshot of Pixel 9");
    expect(host.invoke).toHaveBeenLastCalledWith("devices_simulator_action", {
      platform: android.platform,
      deviceId: android.id,
      action: "live_screenshot",
      value: null,
      transportId: 42,
    });
    click("Pause preview");
  } finally {
    vi.unstubAllGlobals();
  }
});
