import "@app/setup/settingsSections";
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useDevicePreferences as store } from "./device-preferences/store";
import { projectPreferences } from "./device-preferences/registry";
import { initialPreferencesState } from "./device-preferences/settingResolution";
import { SettingsPageScope } from "./device-preferences/SettingScope";
import { SnapShotSection } from "./sections/SnapShotSection";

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

it("shows an explicit system access check with a saved opt-in and defaults to the Shift pair", () => {
  store.setState({ state: { ...initialPreferencesState({}), values: { [key]: true } } });
  const change = renderSetting();
  expect(screen.getByRole("button", { name: "Check access" })).toBeTruthy();
  expect(screen.getByText("Both Shift keys")).toBeTruthy();
  expect(change).not.toHaveBeenCalled();
  expect(invoke).not.toHaveBeenCalled();
});
