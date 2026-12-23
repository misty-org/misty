import "@/setup/settings_sections";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { CombinedDiffViewer, TurnReviewDialog } from "@misty/ui";
import { useDiffDisplay } from "./diff_display";
import { useDevicePreferences as store, setSettingsStaging } from "./device-preferences/store";
import type { DevicePreferencesState } from "./device-preferences/setting_resolution";
import { projectPreferences } from "./device-preferences/registry";
import { SettingsPageScope } from "./device-preferences/SettingScope";
import { DiffsSection } from "./sections/DiffsSection";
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
const file = {
  path: "src/app.ts",
  added: 1,
  removed: 1,
  patch:
    "diff --git a/src/app.ts b/src/app.ts\n--- a/src/app.ts\n+++ b/src/app.ts\n@@ -1 +1 @@\n- previous\n+previous\n",
};
const scope = "fixture-a";
const configure = (name: string) => store.getState().configure(name, {});
function GitReview() {
  const display = useDiffDisplay();
  return <CombinedDiffViewer {...display} files={[file]} />;
}
function TurnReview() {
  const display = useDiffDisplay();
  return (
    <TurnReviewDialog
      files={[{ ...file, changes: [file] }]}
      initialPath={file.path}
      onClose={vi.fn()}
      display={display}
    />
  );
}
function Settings() {
  const state = store((s) => s.state);
  return (
    <SettingsPageScope.Provider value={{ page: "diffs", owner: "device" }}>
      <DiffsSection
        document={projectPreferences({}, state?.values ?? {})}
        working={false}
        onSettingChange={(_section, key, value) => {
          if (typeof value !== "string" && typeof value !== "boolean")
            throw new Error("Invalid value");
          void store.getState().edit("app.diffs." + key, value, { stage: true });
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

it("saves Git toolbar choices across reload, reads them in a turn and scopes them to the device profile", async () => {
  const git = render(<GitReview />);
  fireEvent.click(screen.getByRole("button", { name: "Split diff" }));
  fireEvent.click(screen.getByRole("button", { name: "Wrap lines" }));
  fireEvent.click(screen.getByRole("button", { name: "Hide whitespace changes" }));
  expect(screen.getByText("Only indentation or trailing whitespace changed")).toBeTruthy();
  await waitFor(() =>
    expect(disk.get(scope)?.values).toMatchObject({
      "app.diffs.layout": "split",
      "app.diffs.wrap": true,
      "app.diffs.ignore_whitespace": true,
    }),
  );
  git.unmount();
  store.getState().disconnect();
  await configure(scope);
  const turn = render(<TurnReview />);
  expect(screen.getByText("No changes after ignoring whitespace")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Hide whitespace changes" }));
  expect(screen.getByRole("radio", { name: "Split" }).getAttribute("aria-checked")).toBe("true");
  expect(screen.getByRole("button", { name: "Wrap lines" }).getAttribute("aria-pressed")).toBe(
    "true",
  );
  fireEvent.click(screen.getByRole("radio", { name: "Unified" }));
  await waitFor(() => expect(disk.get(scope)?.values["app.diffs.layout"]).toBe("unified"));
  turn.unmount();
  await configure("fixture-b");
  const other = render(<GitReview />);
  expect(screen.getByRole("button", { name: "Wrap lines" }).getAttribute("aria-pressed")).toBe(
    "false",
  );
  expect(screen.getByRole("button", { name: "Auto layout" }).getAttribute("aria-pressed")).toBe(
    "true",
  );
  other.unmount();
  await configure(scope);
  render(<GitReview />);
  expect(screen.getByRole("button", { name: "Wrap lines" }).getAttribute("aria-pressed")).toBe(
    "true",
  );
  expect(screen.getByRole("button", { name: "Unified diff" }).getAttribute("aria-pressed")).toBe(
    "true",
  );
});

it("previews staged settings, discards safely, and resets individual values", async () => {
  setSettingsStaging(true);
  render(
    <>
      <Settings />
      <GitReview />
    </>,
  );
  const toggle = screen.getByRole("switch", { name: "Wrap long lines" });
  fireEvent.click(toggle);
  expect(screen.getByRole("button", { name: "Wrap lines" }).getAttribute("aria-pressed")).toBe(
    "true",
  );
  expect(disk.get(scope)?.values["app.diffs.wrap"]).toBeUndefined();
  await act(async () => store.getState().discardStaged());
  expect(screen.getByRole("button", { name: "Wrap lines" }).getAttribute("aria-pressed")).toBe(
    "false",
  );
  fireEvent.click(toggle);
  await act(async () => store.getState().saveStaged());
  expect(disk.get(scope)?.values["app.diffs.wrap"]).toBe(true);
  fireEvent.click(screen.getByLabelText("Reset Wrap long lines to default"));
  await act(async () => store.getState().saveStaged());
  expect(disk.get(scope)?.values["app.diffs.wrap"]).toBeUndefined();
});

it("finds device settings by their labels and applies initial fold and palette without hiding the file controls", async () => {
  for (const keyword of ["stacked", "word wrap", "whitespace", "collapsed", "blue orange"])
    expect(searchSettings(keyword).some((row) => row.page === "diffs")).toBe(true);
  await store.getState().edit("app.diffs.files_collapsed", true);
  await store.getState().edit("app.diffs.color_scheme", "blue-orange");
  const { container } = render(<GitReview />);
  expect(screen.queryByRole("region", { name: "Changes to src/app.ts" })).toBeNull();
  const fold = container.querySelector<HTMLElement>(".misty-diff-view-fold");
  fireEvent.click(fold!);
  expect(
    screen
      .getByRole("region", { name: "Changes to src/app.ts" })
      .closest('[data-diff-color-scheme="blue-orange"]'),
  ).toBeTruthy();
});

it("saves a keyboard layout change from a turn and leaves the turn open", async () => {
  render(<TurnReview />);
  const automatic = screen.getByRole("radio", { name: "Auto" });
  fireEvent.keyDown(automatic, { key: "End" });
  await waitFor(() => expect(disk.get(scope)?.values["app.diffs.layout"]).toBe("split"));
  const split = screen.getByRole("radio", { name: "Split" });
  expect(split.getAttribute("aria-checked")).toBe("true");
  fireEvent.keyDown(split, { key: "Home" });
  await waitFor(() => expect(disk.get(scope)?.values["app.diffs.layout"]).toBe("auto"));
  expect(automatic.getAttribute("aria-checked")).toBe("true");
});
