import "@/setup/settings_sections";
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { readSideThreadOpenTarget, sideThreadOpenTarget } from "./chat_options";
import { useDevicePreferences as store, setSettingsStaging } from "./device-preferences/store";
import type { DevicePreferencesState } from "./device-preferences/setting_resolution";
import { projectPreferences } from "./device-preferences/registry";
import { SettingsPageScope } from "./device-preferences/SettingScope";
import { ChatSection } from "./sections/ChatSection";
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
const scope = "chat-A";
const configure = (name: string) => store.getState().configure(name, {});
function Settings() {
  const state = store((s) => s.state);
  return (
    <SettingsPageScope.Provider value={{ page: "chat", owner: "device" }}>
      <ChatSection
        document={projectPreferences({}, state?.values ?? {})}
        working={false}
        onSettingChange={(_section, key, value) => {
          if (typeof value !== "string" && typeof value !== "boolean")
            throw new Error("Invalid value");
          void store.getState().edit("app.chat." + key, value, { stage: true });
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

it("opens helpers in the side panel by default and finds the control from search", () => {
  expect(sideThreadOpenTarget()).toBe("panel");
  expect(readSideThreadOpenTarget("external")).toBe("panel");
  expect(searchSettings("helpers").some((result) => result.page === "chat")).toBe(true);
});
it("keeps the choice apart from a second profile's", async () => {
  await store.getState().edit("app.chat.side_thread_open_target", "main");
  expect(sideThreadOpenTarget()).toBe("main");
  await configure("chat-B");
  expect(sideThreadOpenTarget()).toBe("panel");
  await configure(scope);
  render(<Settings />);
  expect(screen.getByText("Main view")).toBeTruthy();
});
