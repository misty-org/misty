import { beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  effect: undefined as undefined | ((document: Record<string, unknown>, portable: boolean) => void),
  previews: vi.fn(),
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
vi.mock("@/features/file-access", () => ({ configureLinkPreviews: host.previews }));
vi.mock("@/shell", () => ({ configureStartupPreference: host.startup }));

await import("./settings_effects");

const apply = (document: Record<string, unknown>) => host.effect!(document, true);

beforeEach(() => {
  host.previews.mockClear();
  host.startup.mockClear();
});

describe("settings that reach other features", () => {
  it("passes the browser and startup choices on, defaulting what isn't set", () => {
    apply({});
    expect(host.previews).toHaveBeenCalledWith(true);
    expect(host.startup).toHaveBeenCalledWith({ reopenLastSession: true });
    apply({
      general: {
        browser_link_previews: false,
        reopen_last_session: false,
      },
    });
    expect(host.previews).toHaveBeenLastCalledWith(false);
    expect(host.startup).toHaveBeenLastCalledWith({
      reopenLastSession: false,
    });
  });
});
