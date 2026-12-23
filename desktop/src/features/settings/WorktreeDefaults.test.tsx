import "@/setup/settings_sections";
import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { useDevicePreferences as store, setSettingsStaging } from "./device-preferences/store";
import type { DevicePreferencesState } from "./device-preferences/setting_resolution";
import { projectPreferences, portableValues } from "./device-preferences/registry";
import { SettingsPageScope } from "./device-preferences/SettingScope";
import { WorktreesSection } from "./sections/WorktreesSection";
import { searchSettings } from "./components/SettingsSearchResults";
import { useWorktreeDefaults } from "./worktree_defaults";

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
const scope = "fixture-a";
const configure = (name: string) => store.getState().configure(name, {});
function Settings() {
  const state = store((s) => s.state);
  return (
    <SettingsPageScope.Provider value={{ page: "worktrees", owner: "device" }}>
      <WorktreesSection
        document={projectPreferences({}, state?.values ?? {})}
        working={false}
        onSettingChange={(section, key, value) => {
          if (typeof value !== "string" && typeof value !== "boolean")
            throw new Error("Invalid value");
          void store.getState().edit("app." + section + "." + key, value, { stage: true });
        }}
      />
      <output>{JSON.stringify(useWorktreeDefaults())}</output>
    </SettingsPageScope.Provider>
  );
}

beforeEach(async () => {
  vi.stubGlobal("BroadcastChannel", undefined);
  await configure(scope);
  setSettingsStaging(true);
});
afterEach(() => {
  cleanup();
  setSettingsStaging(false);
  store.getState().disconnect();
  disk.clear();
  vi.unstubAllGlobals();
});
const input = () => screen.getByRole("textbox", { name: "Branch prefix" }) as HTMLInputElement;
const toggle = () => screen.getByRole("switch", { name: "Start new worktrees from remote" });
const set = (value: string) => {
  fireEvent.change(input(), { target: { value } });
  fireEvent.blur(input());
};

it("routes searches and stages, saves, scopes and resets worktree settings", async () => {
  for (const query of ["branch naming", "upstream", "origin", "branch prefix"])
    expect(searchSettings(query).some((item) => item.page === "worktrees")).toBe(true);
  render(<Settings />);
  expect(toggle().getAttribute("aria-checked")).toBe("false");
  expect(input().value).toBe("");
  set("  feature/docs/ ");
  fireEvent.click(toggle());
  expect(input().value).toBe("feature/docs");
  expect(disk.get(scope)?.values["app.worktrees.branch_prefix"]).toBeUndefined();
  await act(async () => store.getState().discardStaged());
  expect(input().value).toBe("");
  set("feature/docs/");
  fireEvent.click(toggle());
  await act(async () => store.getState().saveStaged());
  expect(disk.get(scope)?.values).toMatchObject({
    "app.worktrees.branch_prefix": "feature/docs",
    "app.worktrees.start_from_remote": true,
  });
  await act(async () => configure("other"));
  expect(input().value).toBe("");
  expect(toggle().getAttribute("aria-checked")).toBe("false");
  await act(async () => configure(scope));
  expect(screen.getByText('{"branchPrefix":"feature/docs","startFromRemote":true}')).toBeTruthy();
  fireEvent.click(screen.getByLabelText("Reset Branch prefix to default"));
  fireEvent.click(screen.getByLabelText("Reset Start new worktrees from remote to default"));
  await act(async () => store.getState().saveStaged());
  expect(input().value).toBe("");
  expect(toggle().getAttribute("aria-checked")).toBe("false");
});

it("rejects invalid prefixes at both the editor and saved preference boundary", async () => {
  render(<Settings />);
  for (const invalid of ["../other", "topic//", "/root", "-", "x.lock", "a b", "a".repeat(100)]) {
    set(invalid);
    expect(input().getAttribute("aria-invalid")).toBe("true");
    expect(portableValues({ worktrees: { branch_prefix: invalid } })).toEqual({
      "app.worktrees.branch_prefix": "",
    });
    await expect(store.getState().edit("app.worktrees.branch_prefix", invalid)).rejects.toThrow();
  }
  fireEvent.keyDown(input(), { key: "Escape" });
  expect(input().value).toBe("");
});
