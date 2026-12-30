import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const target = window as { __MISTY_PLATFORM__?: unknown };

async function reachable(platform: string) {
  target.__MISTY_PLATFORM__ = { platform, arch: "x86_64", version: "1" };
  const { shortcutCommandsById } = await import("@/shared/shortcuts/registry");
  const { registerSettingsSections, settingsPage } =
    await import("@/features/settings/SettingsRegistry");
  const { useSidePanel } = await import("@/features/agents/context-panel/side_panel_store");
  registerSettingsSections(["general", "browser"], async () => ({}));
  // The panel remembers what was open, so an earlier run's Browser would be closed here instead.
  useSidePanel.setState({ panes: [] });
  useSidePanel.getState().toggle("browser");
  return {
    shortcut: shortcutCommandsById.has("chat.browser"),
    settings: settingsPage("browser")?.id,
    panes: useSidePanel.getState().panes,
  };
}

describe("where the Browser can be reached", () => {
  beforeEach(() => vi.resetModules());
  afterEach(() => delete target.__MISTY_PLATFORM__);

  it.each(["macos", "windows", "linux"])("offers it everywhere on %s", async (platform) => {
    expect(await reachable(platform)).toEqual({
      shortcut: true,
      settings: "browser",
      panes: ["browser"],
    });
  });
});
