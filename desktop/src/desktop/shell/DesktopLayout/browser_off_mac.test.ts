import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const target = window as { __MISTY_PLATFORM__?: unknown };

async function reachable(platform: string) {
  target.__MISTY_PLATFORM__ = { platform, arch: "x86_64", version: "1" };
  const { desktopPageFromRoute } = await import("@/features/app-windows/tabs/route_surface");
  const { shortcutCommandsById } = await import("@/shared/shortcuts/registry");
  const { registerSettingsSections, settingsPage } =
    await import("@/features/settings/SettingsRegistry");
  const { useSidePanel } = await import("@/features/agents/context-panel/side_panel_store");
  const { offeredTools } = await import("@/features/agents/tools");
  registerSettingsSections(["general", "browser"], async () => ({}));
  useSidePanel.getState().toggle("browser");
  const tools = Object.keys(offeredTools());
  return {
    page: desktopPageFromRoute("/browser"),
    shortcut: shortcutCommandsById.has("chat.browser"),
    settings: settingsPage("browser")?.id,
    panes: useSidePanel.getState().panes,
    browserTools: tools.some((name) => name.startsWith("browser.") || name === "screen.open"),
    otherTools: tools.includes("shell.run"),
  };
}

describe("where the Browser can be reached", () => {
  beforeEach(() => vi.resetModules());
  afterEach(() => delete target.__MISTY_PLATFORM__);

  it("offers it everywhere on a Mac", async () => {
    expect(await reachable("macos")).toEqual({
      page: "browser",
      shortcut: true,
      settings: "browser",
      panes: ["browser"],
      browserTools: true,
      otherTools: true,
    });
  });

  it.each(["windows", "linux"])("offers it nowhere on %s", async (platform) => {
    expect(await reachable(platform)).toEqual({
      page: "workbench",
      shortcut: false,
      settings: undefined,
      panes: [],
      browserTools: false,
      otherTools: true,
    });
  });
});
