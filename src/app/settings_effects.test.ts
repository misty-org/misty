import { beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  effect: undefined as undefined | ((document: Record<string, unknown>, portable: boolean) => void),
  previews: vi.fn(),
  search: vi.fn(),
  startup: vi.fn(),
}));

vi.mock("@/features/settings", async () => {
  const values = await import("@/features/settings/settings_values");
  return {
    onSettingsApplied: (effect: typeof host.effect) => {
      host.effect = effect;
    },
    settingsBoolean: values.booleanSetting,
    settingsNumber: values.numberSetting,
    settingsString: values.stringSetting,
  };
});
vi.mock("@/features/browser", () => ({ configureWebSearch: host.search }));
vi.mock("@/features/files", () => ({ configureLinkPreviews: host.previews }));
vi.mock("@/app/shell", () => ({ configureStartupPreference: host.startup }));

await import("./settings_effects");
const { useDockingLayoutStore } = await import("@/app/shell/docking_layout");

const apply = (document: Record<string, unknown>, portable = true) =>
  host.effect!(document, portable);

beforeEach(() => {
  useDockingLayoutStore.setState({ savedLayouts: [] });
  host.previews.mockClear();
  host.search.mockClear();
  host.startup.mockClear();
});

describe("settings that reach other features", () => {
  it("passes the browser and startup choices on, defaulting what isn't set", () => {
    apply({});
    expect(host.previews).toHaveBeenCalledWith(true);
    expect(host.search).toHaveBeenCalledWith({ suggestions: true });
    expect(host.startup).toHaveBeenCalledWith({ reopenLastSession: true, startupViewIndex: 0 });
    apply({
      general: {
        browser_link_previews: false,
        browser_search_suggestions: false,
        reopen_last_session: false,
        startup_view_index: 2,
      },
    });
    expect(host.previews).toHaveBeenLastCalledWith(false);
    expect(host.search).toHaveBeenLastCalledWith({ suggestions: false });
    expect(host.startup).toHaveBeenLastCalledWith({
      reopenLastSession: false,
      startupViewIndex: 2,
    });
  });

  it("keeps the valid saved layouts, set the way the window draws them", () => {
    apply({
      appearance: {
        saved_layouts_json: JSON.stringify([
          { id: "a", name: "Wide", navigation: "left", tabs: "right" },
          { id: "b", name: "Bad", navigation: "middle", tabs: "left" },
          { name: "No id", navigation: "left", tabs: "left" },
        ]),
      },
    });
    expect(useDockingLayoutStore.getState().savedLayouts).toEqual([
      { id: "a", name: "Wide", navigation: "left", tabs: "right" },
    ]);
  });

  it("leaves the layouts alone when they aren't portable or can't be read", () => {
    const layouts = JSON.stringify([{ id: "a", name: "Wide", navigation: "left", tabs: "left" }]);
    apply({ appearance: { saved_layouts_json: layouts } }, false);
    expect(useDockingLayoutStore.getState().savedLayouts).toEqual([]);
    apply({ appearance: { saved_layouts_json: "{oops" } });
    expect(useDockingLayoutStore.getState().savedLayouts).toEqual([]);
    expect(host.startup).toHaveBeenCalledTimes(2);
  });
});
