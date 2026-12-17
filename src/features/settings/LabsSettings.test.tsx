import "@/setup/settings_sections";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useLabOptions, readLabOptions } from "./lab_options";
import { settingsPage } from "./SettingsRegistry";
import { useDevicePreferences as store, setSettingsStaging } from "./device-preferences/store";
import type { DevicePreferencesState } from "./device-preferences/setting_resolution";
import { projectPreferences } from "./device-preferences/registry";
import { SettingsPageScope } from "./device-preferences/SettingScope";
import { LabsSection } from "./sections/LabsSection";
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
function Settings() {
  const state = store((s) => s.state);
  return (
    <SettingsPageScope.Provider value={{ page: "labs", owner: "device" }}>
      <LabsSection
        document={projectPreferences({}, state?.values ?? {})}
        working={false}
        onSettingChange={(_section, key, value) => {
          if (typeof value !== "string" && typeof value !== "boolean")
            throw new Error("Invalid value");
          void store.getState().edit("app.labs." + key, value, { stage: true });
        }}
      />
    </SettingsPageScope.Provider>
  );
}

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

function Consumer() {
  const labs = useLabOptions();
  return (
    <span>
      {labs.folders ? (labs.twoLines ? "Detailed folders" : "Compact folders") : "No folders"}
    </span>
  );
}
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
it("requires opt-in, stores per device profile and preserves choices while paused", async () => {
  setSettingsStaging(true);
  render(
    <>
      <Settings />
      <Consumer />
    </>,
  );
  const toggle = (name: string) => fireEvent.click(screen.getByRole("switch", { name }));
  const accept = "Try experimental features";
  const folders = "Group threads by project";
  const details = "Two-line folder rows";
  toggle(folders);
  expect(screen.getByText("No folders")).toBeTruthy();
  toggle(accept);
  toggle(folders);
  expect(screen.getByText("Compact folders")).toBeTruthy();
  toggle(details);
  expect(screen.getByText("Detailed folders")).toBeTruthy();
  await act(async () => store.getState().saveStaged());
  toggle(accept);
  expect(screen.getByText("No folders")).toBeTruthy();
  await act(async () => store.getState().discardStaged());
  expect(screen.getByText("Detailed folders")).toBeTruthy();
  await act(async () => configure("labs-b"));
  expect(screen.getByText("No folders")).toBeTruthy();
  await act(async () => configure(scope));
  expect(screen.getByText("Detailed folders")).toBeTruthy();
  fireEvent.click(screen.getByLabelText("Reset Two-line folder rows to default"));
  expect(screen.getByText("Compact folders")).toBeTruthy();
});
