import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@/shared/platform/native_invoke", () => ({
  invoke: vi.fn(async () => {
    throw new Error("not here");
  }),
}));
vi.mock("@/features/settings", () => ({
  DesktopSettingsRow: ({ label, children }: { label: string; children: ReactNode }) => (
    <div role="group" aria-label={label}>
      {children}
    </div>
  ),
}));
vi.mock("@/features/settings/SettingsControls", () => ({
  DropdownControl: ({
    value,
    options,
    onValueChange,
  }: {
    value: string;
    options: { value: string; label: string }[];
    onValueChange(value: string): void;
  }) => (
    <select
      aria-label="Microphone"
      value={value}
      onChange={(event) => onValueChange(event.target.value)}
    >
      {options.map((option) => (
        <option key={option.value} value={option.value}>
          {option.label}
        </option>
      ))}
    </select>
  ),
}));

import { useSavedInputDevice } from "@/features/voice/input_device";
import { MicrophoneRow } from "./DevicesSection";
import type { SettingsContentProps } from "@/features/settings";

function settingsProps(): SettingsContentProps {
  return {
    document: {},
    launchOnLogin: null,
    working: false,
    onSettingChange: vi.fn(),
    onLoad: vi.fn(async () => undefined),
    onShortcutChange: vi.fn(async () => undefined),
    onShortcutReassign: vi.fn(async () => undefined),
    onResetShortcuts: vi.fn(async () => undefined),
    shortcuts: null,
    app: null,
  };
}

let devices: { kind: string; deviceId: string; label: string }[];
const changes = new Set<() => void>();
const media = {
  enumerateDevices: vi.fn(async () => devices),
  addEventListener: vi.fn((_: string, listener: () => void) => changes.add(listener)),
  removeEventListener: vi.fn((_: string, listener: () => void) => changes.delete(listener)),
};

beforeEach(() => {
  devices = [
    { kind: "audioinput", deviceId: "default", label: "Default" },
    { kind: "audioinput", deviceId: "usb", label: "USB Mic" },
    { kind: "audioinput", deviceId: "blank", label: " " },
    { kind: "videoinput", deviceId: "cam", label: "Camera" },
  ];
  Object.defineProperty(navigator, "mediaDevices", { configurable: true, value: media });
  useSavedInputDevice.setState({ value: "" });
});

afterEach(cleanup);

const picker = () => screen.getByRole("combobox", { name: "Microphone" }) as HTMLSelectElement;

describe("the microphone setting", () => {
  it("lists this computer's microphones and saves the one picked", async () => {
    const { unmount } = render(<MicrophoneRow {...settingsProps()} />);
    await waitFor(() =>
      expect([...picker().options].map((option) => option.textContent)).toEqual([
        "System default",
        "USB Mic",
        "Microphone 2",
      ]),
    );
    fireEvent.change(picker(), { target: { value: "usb" } });
    expect(useSavedInputDevice.getState().value).toBe("usb");
    expect(picker().value).toBe("usb");
    devices = [{ kind: "audioinput", deviceId: "bt", label: "Headset" }];
    await act(async () => {
      for (const change of changes) change();
    });
    expect([...picker().options].map((option) => option.textContent)).toEqual([
      "System default",
      "Headset",
    ]);
    expect(picker().value).toBe("");
    unmount();
    expect(changes.size).toBe(0);
  });

  it("keeps the default when devices can't be listed", async () => {
    media.enumerateDevices.mockRejectedValueOnce(new Error("denied"));
    render(<MicrophoneRow {...settingsProps()} />);
    await act(async () => undefined);
    expect([...picker().options].map((option) => option.textContent)).toEqual(["System default"]);
  });

  it("works without media devices at all", async () => {
    Object.defineProperty(navigator, "mediaDevices", { configurable: true, value: undefined });
    render(<MicrophoneRow {...settingsProps()} />);
    await act(async () => undefined);
    expect(picker().options).toHaveLength(1);
  });
});
