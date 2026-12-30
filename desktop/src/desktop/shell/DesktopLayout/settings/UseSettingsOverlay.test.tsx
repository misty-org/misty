import { act, cleanup, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const settings = vi.hoisted(() => ({
  unsaved: false,
  setActiveSection: vi.fn(),
  open: { setState: vi.fn() },
}));

vi.mock("@/features/settings", () => ({
  blockIfUnsaved: () => settings.unsaved,
  openSettingsEvent: "misty:open-settings",
  useSettingsOpen: settings.open,
  useSettingsStore: { getState: () => ({ setActiveSection: settings.setActiveSection }) },
}));

const { useSettingsOverlay } = await import("./use_settings_overlay");

function setup() {
  const refreshUser = vi.fn(async () => undefined);
  const hook = renderHook(() => useSettingsOverlay({ refreshUser }));
  return { hook, refreshUser };
}

const fire = (name: string, detail?: unknown) =>
  act(() => {
    window.dispatchEvent(new CustomEvent(name, { detail }));
  });

beforeEach(() => {
  settings.unsaved = false;
  settings.setActiveSection.mockClear();
  settings.open.setState.mockClear();
});
afterEach(cleanup);

describe("the Settings overlay", () => {
  it("opens on request, at the section asked for, and tells the app it is open", () => {
    const { hook } = setup();
    fire("misty:open-settings", { section: "shortcuts", focus: "shortcut hints" });
    expect(hook.result.current.settingsOpen).toBe(true);
    expect(settings.setActiveSection).toHaveBeenCalledWith("shortcuts", "shortcut hints");
    expect(settings.open.setState).toHaveBeenLastCalledWith({ open: true });
    fire("misty:open-settings", null);
    expect(settings.setActiveSection).toHaveBeenCalledTimes(1);
  });

  it("closes and refreshes the account, unless something is unsaved", () => {
    const { hook, refreshUser } = setup();
    act(() => hook.result.current.openAccountSettings());
    expect(settings.setActiveSection).toHaveBeenCalledWith("account");
    settings.unsaved = true;
    fire("misty:close-settings");
    expect(hook.result.current.settingsOpen).toBe(true);
    settings.unsaved = false;
    fire("misty:close-settings");
    expect(hook.result.current.settingsOpen).toBe(false);
    expect(refreshUser).toHaveBeenCalledTimes(1);
  });

  it("ignores a failed account refresh", () => {
    const refreshUser = vi.fn(async () => {
      throw new Error("offline");
    });
    const hook = renderHook(() => useSettingsOverlay({ refreshUser }));
    act(() => hook.result.current.openSettingsOverlay());
    act(() => hook.result.current.closeSettingsOverlay());
    expect(hook.result.current.settingsOpen).toBe(false);
  });
});
