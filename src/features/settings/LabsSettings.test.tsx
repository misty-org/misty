import "@/setup/settings_sections";
import { cleanup } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { readLabOptions } from "./lab_options";
import { settingsPage } from "./SettingsRegistry";
import { useDevicePreferences as store, setSettingsStaging } from "./device-preferences/store";
import type { DevicePreferencesState } from "./device-preferences/setting_resolution";
import { searchSettings } from "./components/SettingsSearchResults";
const disk = vi.hoisted(() => new Map<string, DevicePreferencesState>());
vi.mock("./device-preferences/persistence", () => ({
  readState: async (scope: string) => ({ state: structuredClone(disk.get(scope) ?? null) }),
  mutateState: async (
    scope: string,
    seed: () => DevicePreferencesState,
    reduce: (state: DevicePreferencesState) => DevicePreferencesState,
  ) => {
    const next = reduce(structuredClone(disk.get(scope) ?? seed()));
    disk.set(scope, structuredClone(next));
    return next;
  },
}));
vi.mock("./preferences/use_settings_store", () => ({
  useSettingsStore: {
    getState: () => ({ applyPreferenceValues: vi.fn(), previewPreferenceValues: vi.fn() }),
  },
}));
const scope = "labs-a";
const configure = (name: string) => store.getState().configure(name, {});

beforeEach(async () => {
  vi.stubGlobal("BroadcastChannel", undefined);
  await configure(scope);
});
afterEach(() => {
  cleanup();
  setSettingsStaging(false);
  store.getState().disconnect();
  disk.clear();
  vi.unstubAllGlobals();
});
it("opens Labs from beta and indexes both folder experiments", () => {
  expect(settingsPage("beta")?.id).toBe("labs");
  for (const keyword of [
    "experimental",
    "boring sidebar",
    "project folders",
    "multiline",
    "two line",
  ])
    expect(searchSettings(keyword).some((hit) => hit.page === "labs")).toBe(true);
  expect(readLabOptions({ accepted: "yes", project_folders: 1, two_line_rows: true })).toEqual({
    accepted: false,
    folders: false,
    twoLines: true,
  });
});
