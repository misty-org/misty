import "@/setup/settings_sections";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useDevicePreferences as store } from "./device-preferences/store";
import { definitionById, projectPreferences } from "./device-preferences/registry";
import { initialPreferencesState } from "./device-preferences/setting_resolution";
import { SettingsPageScope } from "./device-preferences/SettingScope";
import { SnapShotSection } from "./sections/SnapShotSection";
import { searchSettings } from "./components/SettingsSearchResults";
import { playCaptureCue, snapShotsEnabled } from "./snap_shot";

const key = "app.snap-shot.enabled";
const invoke = vi.fn();
beforeEach(() => {
  vi.spyOn(navigator, "platform", "get").mockReturnValue("MacIntel");
  vi.stubGlobal("__TAURI_INTERNALS__", { invoke });
  store.setState({ state: initialPreferencesState({}), ready: true, dirty: false, error: null });
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
  expect(invoke).not.toHaveBeenCalled();
});
function renderSetting() {
  const change = vi.fn();
  render(
    <SettingsPageScope.Provider value={{ page: "snap-shot", owner: "device" }}>
      <SnapShotSection
        document={projectPreferences({}, store.getState().state?.values ?? {})}
        working={false}
        onSettingChange={change}
      />
    </SettingsPageScope.Provider>,
  );
  return change;
}

it("indexes the disabled-by-default setting without initiating OS access", () => {
  expect(definitionById.get(key)).toMatchObject({
    default: false,
    owner: "device",
    platforms: ["desktop"],
  });
  expect(searchSettings("window capture").some((result) => result.page === "snap-shot")).toBe(true);
  const change = renderSetting();
  const toggle = screen.getByRole("switch", { name: "Window snapshots" });
  expect(toggle.getAttribute("aria-checked")).toBe("false");
  expect(snapShotsEnabled()).toBe(false);
  fireEvent.click(toggle);
  expect(change).toHaveBeenCalledExactlyOnceWith("snap-shot", "enabled", true);
});
it("requires a saved opt-in, current preferences and the macOS host", () => {
  store.setState({
    state: { ...initialPreferencesState({}), values: { [key]: true } },
    dirty: true,
  });
  expect(snapShotsEnabled()).toBe(false);
  store.setState({ dirty: false });
  expect(snapShotsEnabled()).toBe(true);
  store.setState({ error: "Unavailable" });
  expect(snapShotsEnabled()).toBe(false);
  store.setState({ error: null, ready: false });
  expect(snapShotsEnabled()).toBe(false);
  store.setState({ ready: true });
  vi.stubGlobal("__TAURI_INTERNALS__", undefined);
  expect(snapShotsEnabled()).toBe(false);
  const change = renderSetting();
  fireEvent.click(screen.getByRole("switch", { name: "Window snapshots" }));
  expect(change).not.toHaveBeenCalled();
  expect(screen.getByText(/require the macOS/)).toBeTruthy();
});

it("shows an explicit system access check with a saved opt-in and defaults to the Shift pair", () => {
  store.setState({ state: { ...initialPreferencesState({}), values: { [key]: true } } });
  const change = renderSetting();
  expect(screen.getByRole("button", { name: "Check access" })).toBeTruthy();
  expect(screen.getByText("Both Shift keys")).toBeTruthy();
  expect(change).not.toHaveBeenCalled();
  expect(invoke).not.toHaveBeenCalled();
});

it("previews the local sound only on choice and honors saved silence for capture", () => {
  const played = vi.fn().mockResolvedValue(undefined);
  const audio = vi.fn();
  vi.stubGlobal(
    "Audio",
    class {
      constructor(url: string) {
        audio(url);
      }
      play = played;
    },
  );
  const setSound = (sound: string) =>
    store.setState({
      state: {
        ...initialPreferencesState({}),
        values: { [key]: true, "app.snap-shot.sound": sound },
      },
    });
  playCaptureCue();
  setSound("off");
  const change = renderSetting();
  playCaptureCue();
  expect(played).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("Click"));
  expect(change).toHaveBeenCalledExactlyOnceWith("snap-shot", "sound", "camera-shutter");
  expect(played).toHaveBeenCalledTimes(1);
  const click = audio.mock.calls[0]![0];
  setSound("soft-pop");
  playCaptureCue();
  expect(played).toHaveBeenCalledTimes(2);
  expect(audio.mock.calls[1]![0]).not.toBe(click);
  store.setState({ dirty: true });
  playCaptureCue();
  expect(played).toHaveBeenCalledTimes(2);
});
