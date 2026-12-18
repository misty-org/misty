import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { PluginsPage, pluginScope } from "./index";

const env = vi.hoisted(() => ({
  invoke: vi.fn(),
}));

vi.mock("@/shared/platform/native_invoke", () => ({ invoke: env.invoke }));
vi.mock("@/features/shortcuts", () => ({
  invokeShortcutCommand: vi.fn(() => true),
  detectShortcutPlatform: () => "macos",
  registerShortcutFallback: () => () => {},
}));

const samplePlugin = {
  name: "herdr.git-panel",
  version: "1.2.0",
  description: "Git status panel for Herdr",
  entry: "plugin.wasm",
  permissions: ["shell:read"],
  enabled: true,
  path: "~/.config/herdr/plugins/herdr.git-panel",
  source: "https://github.com/misty-org/herdr-git-panel.git",
  runtime: "wasm",
  hooks: ["on_pane_focus"],
  commands: ["git.status"],
  keybindings: [],
  running: true,
};

describe("Herdr plugin management & external connectors", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    env.invoke.mockImplementation(async (command: string, args?: Record<string, unknown>) => {
      if (command === "settings_session_state") return { revision: 0, state: null };
      if (command === "host_plugins_list") return [samplePlugin];
      if (command === "host_plugin_install") {
        return [
          samplePlugin,
          {
            ...samplePlugin,
            name: (args?.name as string) || "herdr.new",
            source: String(args?.source ?? ""),
          },
        ];
      }
      if (command === "host_plugin_uninstall") return [];
      if (command === "direct_apps_list") return [];
      if (command === "skills_discover") return [];
      return null;
    });
  });

  afterEach(cleanup);

  it("installs a Herdr plugin, removes an existing one, and renders coming-soon connectors", async () => {
    render(<PluginsPage scope={pluginScope("user", "default", "alpha")} />);

    const heading = await screen.findByText("External bot connectors");
    const connectors = within(heading.closest("section")!);
    expect(connectors.getByText("Slack")).toBeTruthy();
    expect(connectors.getByText("Discord")).toBeTruthy();
    expect(connectors.getByText("Telegram")).toBeTruthy();
    expect(connectors.getByText("WhatsApp")).toBeTruthy();
    expect(connectors.getByText("Microsoft Teams")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: "Install Herdr plugin" }));
    const dialog = within(screen.getByRole("dialog"));
    fireEvent.change(dialog.getByLabelText("Plugin source"), {
      target: { value: "https://github.com/org/demo-herdr-plugin.git" },
    });
    fireEvent.change(dialog.getByLabelText("Plugin name"), {
      target: { value: "demo-plugin" },
    });
    fireEvent.click(dialog.getByRole("button", { name: "Install" }));

    await waitFor(() =>
      expect(env.invoke).toHaveBeenCalledWith("host_plugin_install", {
        source: "https://github.com/org/demo-herdr-plugin.git",
        name: "demo-plugin",
      }),
    );

    const card = await screen.findByRole("button", { name: "herdr.git-panel, Herdr Shell" });
    fireEvent.click(card);
    fireEvent.click(await screen.findByRole("button", { name: "Remove" }));
    const confirmRemove = await screen
      .findByRole("button", { name: "Remove plugin" })
      .catch(() => screen.getAllByRole("button", { name: "Remove" }).pop()!);
    fireEvent.click(confirmRemove);

    await waitFor(() =>
      expect(env.invoke).toHaveBeenCalledWith("host_plugin_uninstall", {
        name: "herdr.git-panel",
      }),
    );
  });
});
