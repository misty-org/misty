import { describe, expect, it } from "vitest";
import {
  effectiveValues,
  editPreference,
  initialPreferencesState,
  migratePreferencesState,
  resolveSetting,
} from "./setting_resolution";
import {
  portableValues,
  projectPreferences,
  definitionById,
  validPreference,
  settingDefinitions,
} from "./registry";
describe("device settings", () => {
  it("registers every preference for the desktop app", () => {
    expect(
      settingDefinitions.every((d) => d.platforms.length === 1 && d.platforms[0] === "desktop"),
    ).toBe(true);
    expect(
      portableValues({
        general: {
          launch_on_login: true,
        },
        appearance: { theme_mode: "light" },
        ai: { api_key: "secret" },
        custom: { value: true },
      }),
    ).toEqual({
      "app.appearance.theme": "light",
      "app.startup.login": true,
    });
  });
  it("projects shared settings and preserves unknown namespaces", () => {
    const next = projectPreferences(
      { appearance: { theme_mode: "dark" }, plugin: { future: true } },
      { "app.appearance.theme": "light", "app.zoom": 2 },
    );
    expect(next.appearance).toMatchObject({ theme_mode: "light" });
    expect(next.plugin).toEqual({ future: true });
    expect(next.appearance).toMatchObject({ app_zoom: 2 });
  });
  it("migrates the effective legacy profile and overrides into this device's values", () => {
    const migrated = migratePreferencesState(
      {
        version: 1,
        selectedProfileId: "work",
        profiles: { work: { values: { "app.appearance.theme": "light" } } },
        overrides: { work: { "app.startup.login": true } },
      },
      { appearance: { app_zoom: 1.25 } },
    );
    expect(migrated.values).toMatchObject({
      "app.appearance.theme": "light",
      "app.startup.login": true,
      "app.zoom": 1.25,
    });
    expect(migrated).not.toHaveProperty("overrides");
    expect(migrated).not.toHaveProperty("selectedProfileId");
  });
  it("turns an earlier synced state into local values: the copy with its queued edits applied", () => {
    const migrated = migratePreferencesState(
      {
        version: 2,
        profile: { values: { "app.zoom": 2, "files.startingFolder": "/old" } },
        seed: {},
        outbox: [
          { id: "retired", set: { "files.hidden": true }, unset: [] },
          { id: "mixed", set: { "app.zoom": 1.25 }, unset: ["files.startingFolder"] },
        ],
      },
      {},
    );
    expect(migrated).toEqual({ version: 3, values: { "app.zoom": 1.25 } });
  });
  it("keeps current values and drops ones that are no longer valid", () => {
    expect(
      migratePreferencesState(
        {
          version: 3,
          values: { "app.zoom": 1.5, "app.zoom.future": 1, "app.appearance.theme": "x" },
        },
        {},
      ),
    ).toEqual({ version: 3, values: { "app.zoom": 1.5 } });
  });
  it("starts from the legacy document when nothing was saved", () => {
    expect(migratePreferencesState(null, { appearance: { app_zoom: 1.25 } }).values).toEqual({
      "app.zoom": 1.25,
    });
  });
  it("edits and resets a value locally", () => {
    const state = editPreference(initialPreferencesState({}), "app.startup.login", true);
    expect(effectiveValues(state)).toEqual({ "app.startup.login": true });
    expect(resolveSetting(state, "app.startup.login")).toEqual({
      value: true,
      source: "device",
    });
    const reset = editPreference(state, "app.startup.login", undefined);
    expect(effectiveValues(reset)).toEqual({});
    expect(resolveSetting(reset, "app.startup.login")).toEqual({
      value: false,
      source: "default",
    });
    expect(editPreference(state, "app.startup.login", true)).toBe(state);
  });
  it("rejects invalid values and malformed JSON settings", () => {
    expect(() => editPreference(initialPreferencesState({}), "app.zoom", 10)).toThrow();
    expect(validPreference(definitionById.get("app.zoom")!, 10)).toBe(false);
    expect(validPreference(definitionById.get("app.shortcuts.bindings")!, "[broken")).toBe(false);
  });
  it("round-trips through JSON", () => {
    const state = editPreference(initialPreferencesState({}), "app.startup.login", true);
    expect(effectiveValues(JSON.parse(JSON.stringify(state)))).toEqual(effectiveValues(state));
  });
});
