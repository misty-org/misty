import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { encodeFontDataUri, registerPluginFonts } from "./fonts";
import { loadPluginFolder } from "./folder";
import { registerLanguagePacks, translatePluginString } from "./language_packs";
import { change, restore } from "./library";
import { actionIds, inspect } from "./manifest";
import { OFFICIAL_REMOTE_MCP_DIRECTORY, EXTERNAL_OAUTH_PROVIDERS } from "./mcp_directory";
import { PluginsPage } from "./PluginsPage";
import { pluginScope } from "./index";

const env = vi.hoisted(() => ({
  invoke: vi.fn(),
  openExternalLink: vi.fn(async () => {}),
}));
vi.mock("@/shared/platform/native_invoke", () => ({ invoke: env.invoke }));
vi.mock("@/shared/platform/open_external_link", () => ({
  openExternalLink: env.openExternalLink,
}));

// Minimal valid WOFF2 header: signature "wOF2" + TrueType flavor 0x00010000
const VALID_WOFF2 = new Uint8Array([0x77, 0x4f, 0x46, 0x32, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00]);

afterEach(() => {
  cleanup();
});

describe("Declarative extensions", () => {
  it("maps all 15 Orca declarative command actions", () => {
    expect(actionIds.size).toBe(15);
    for (const action of [
      "worktree.history.back",
      "worktree.history.forward",
      "workspace.openBoard",
      "workspace.rename",
      "floatingWorkspace.maximize",
      "sidebar.right.toggle",
      "view.tasks",
      "sidebar.left.toggle",
      "sidebar.sleepingWorkspaces.toggle",
      "tab.rename",
      "sidebar.explorer.toggle",
      "sidebar.search.toggle",
      "sidebar.sourceControl.toggle",
      "sidebar.checks.toggle",
      "sidebar.ports.toggle",
    ]) {
      expect(actionIds.has(action)).toBe(true);
    }
  });

  it("validates WOFF2 fonts, scopes family names, and mounts/unmounts @font-face", () => {
    const manifest = JSON.stringify({
      manifestVersion: 2,
      execution: "data",
      id: "mono-pack",
      name: "Mono Pack",
      version: "1.0.0",
      engines: { orca: ">=1.4.253" },
      capabilities: [],
      contributes: {
        fonts: [{ family: "MistyMono", faces: [{ path: "fonts/mono.woff2", weight: "400" }] }],
      },
    });
    const good = inspect(manifest, "file", {
      "fonts/mono.woff2": encodeFontDataUri("woff2", VALID_WOFF2),
    });
    expect(good.unsupported).toEqual([]);
    expect(good.fonts).toHaveLength(1);
    expect(good.fonts[0].cssFamily).toBe("MistyMono (file.mono-pack)");

    const dispose = registerPluginFonts([{ enabled: true, release: good }]);
    expect(document.querySelector("style[data-misty-plugin-fonts]")?.textContent).toContain(
      "MistyMono (file.mono-pack)",
    );
    dispose();
    expect(document.querySelector("style[data-misty-plugin-fonts]")).toBeNull();

    const bad = inspect(manifest, "file", {
      "fonts/mono.woff2": encodeFontDataUri("woff2", new Uint8Array([0x00, 0x01, 0x02, 0x03])),
    });
    expect(bad.unsupported.length).toBeGreaterThan(0);
  });

  it("validates languagePacks, blocks prototype pollution, and translates strings", () => {
    const manifest = JSON.stringify({
      manifestVersion: 2,
      execution: "data",
      id: "pt-pack",
      name: "Portuguese Pack",
      version: "1.0.0",
      engines: { orca: ">=1.4.246" },
      capabilities: [],
      contributes: {
        languagePacks: [{ locale: "pt-BR", path: "locales/pt-BR.json", displayName: "Português" }],
      },
    });
    const good = inspect(manifest, "file", {
      "locales/pt-BR.json": JSON.stringify({ "nav.plugins": "Extensões" }),
    });
    expect(good.unsupported).toEqual([]);
    const dispose = registerLanguagePacks([{ enabled: true, release: good }]);
    expect(translatePluginString("pt-BR", "nav.plugins", "Plugins")).toBe("Extensões");
    expect(translatePluginString("pt-BR", "__proto__", "fallback")).toBe("fallback");
    dispose();
    expect(translatePluginString("pt-BR", "nav.plugins", "Plugins")).toBe("Plugins");

    const polluted = inspect(manifest, "file", {
      "locales/pt-BR.json": '{"constructor":"bad"}',
    });
    expect(polluted.unsupported.length).toBeGreaterThan(0);
  });

  it("allows settings:own and validates/persists plugin settings across updates", () => {
    const makeManifest = (version: string) =>
      JSON.stringify({
        manifestVersion: 2,
        execution: "sandboxed-ui",
        id: "sync-helper",
        name: "Sync Helper",
        version,
        engines: { orca: ">=1.4.300" },
        capabilities: [{ kind: "settings:own" }],
        contributes: {
          settings: [
            { key: "autoSync", title: "Auto sync", type: "boolean", default: false },
            {
              key: "retries",
              title: "Retries",
              type: "integer",
              minimum: 1,
              maximum: 5,
              default: 2,
            },
          ],
        },
      });

    const v1 = inspect(makeManifest("1.0.0"), "file");
    expect(v1.unsupported).toEqual([]);
    const installed = restore({ revision: 1, state: change([], { install: v1 }) }).installed;
    const updatedDoc = change(installed, { setSetting: v1.key, key: "retries", value: 4 });
    const afterSet = restore({ revision: 2, state: updatedDoc }).installed;
    expect(afterSet[0].settings).toEqual({ retries: 4 });
    expect(() => change(afterSet, { setSetting: v1.key, key: "retries", value: 99 })).toThrow();

    const v2 = inspect(makeManifest("1.1.0"), "file");
    const upgraded = restore({
      revision: 3,
      state: change(afterSet, { install: v2 }),
    }).installed;
    expect(upgraded[0].settings).toEqual({ retries: 4 });
  });

  it("loads native misty-extension.json with skills and blocks reserved publishers on local files", async () => {
    const nativeManifest = JSON.stringify({
      manifestVersion: 1,
      id: "acme-skills",
      publisher: "acme",
      name: "Acme Skills",
      version: "1.0.0",
      engines: { misty: ">=0.1.0" },
      execution: "declarative",
      contributes: {
        skills: [{ id: "deploy-check", path: "skills/deploy/SKILL.md" }],
      },
    });
    const skillText =
      "---\nname: Deploy Check\ndescription: Verify release gates\n---\nRun checks.";
    const entries = [
      { path: "misty-extension.json", text: nativeManifest },
      { path: "skills/deploy/SKILL.md", text: skillText },
    ].map(({ path, text }) => {
      const bytes = new TextEncoder().encode(text);
      return {
        webkitRelativePath: `acme-skills/${path}`,
        size: bytes.length,
        text: async () => text,
        arrayBuffer: async () => bytes.buffer,
      };
    });

    const release = await loadPluginFolder(entries);
    expect(release.mistyNative).toBe(true);
    expect(release.unsupported).toEqual([]);
    expect(release.skills).toHaveLength(1);
    expect(release.skills[0]).toMatchObject({
      id: "deploy-check",
      name: "Deploy Check",
      description: "Verify release gates",
    });

    const impersonator = inspect(
      JSON.stringify({
        manifestVersion: 1,
        id: "fake",
        publisher: "misty",
        name: "Fake Official",
        version: "1.0.0",
        engines: { misty: ">=0.1.0" },
        execution: "declarative",
        contributes: {
          commands: [{ id: "go", title: "Go", action: "view.tasks" }],
        },
      }),
      "file",
    );
    expect(impersonator.unsupported.some((msg) => msg.includes("reserved"))).toBe(true);
  });

  it("ships 12 verified HTTPS Remote MCP servers and 12 Orca-parity OAuth providers", () => {
    expect(OFFICIAL_REMOTE_MCP_DIRECTORY).toHaveLength(12);
    for (const entry of OFFICIAL_REMOTE_MCP_DIRECTORY) {
      expect(entry.url.startsWith("https://")).toBe(true);
    }
    expect(EXTERNAL_OAUTH_PROVIDERS).toHaveLength(12);
  });
});

describe("PluginsPage unified inventory", () => {
  const scope = pluginScope("user", "default", "space-1");
  let hostPlugins: {
    name: string;
    version: string;
    description: string;
    entry: string;
    permissions: string[];
    enabled: boolean;
    path: string;
    source: string;
    runtime: string;
    hooks: string[];
    commands: string[];
    keybindings: string[];
    running: boolean;
  }[];
  let connectedApps: { id: string; app: string; name: string; url: string; created_at: string }[];

  beforeEach(() => {
    vi.clearAllMocks();
    hostPlugins = [
      {
        name: "herdr.git-panel",
        version: "0.4.0",
        description: "Terminal git panel",
        entry: "",
        permissions: ["herdr:native"],
        enabled: true,
        path: "/Users/test/.config/herdr/plugins/git-panel/herdr-plugin.toml",
        source: "herdr",
        runtime: "herdr-native",
        hooks: ["terminal.state"],
        commands: ["git.refresh"],
        keybindings: [],
        running: false,
      },
    ];
    connectedApps = [];
    env.invoke.mockImplementation(async (command: string, args?: Record<string, unknown>) => {
      if (command === "settings_session_state") return { revision: 0, state: null };
      if (command === "host_plugins_list") return hostPlugins;
      if (command === "host_plugin_toggle") {
        hostPlugins = hostPlugins.map((p) =>
          p.name === args?.name ? { ...p, enabled: Boolean(args?.enabled) } : p,
        );
        return hostPlugins;
      }
      if (command === "skills_discover") {
        if (args?.engine === "claude") {
          return [
            {
              id: "pr-review",
              name: "PR Review",
              description: "Review pull requests",
              scope: "user",
              path: "~/.claude/skills/pr-review/SKILL.md",
            },
          ];
        }
        return [];
      }
      if (command === "direct_apps_list") return connectedApps;
      if (command === "direct_apps_connect") {
        connectedApps = [
          {
            id: "conn-linear",
            app: "linear",
            name: String(args?.name ?? "Linear"),
            url: String(args?.url ?? "https://mcp.linear.app/mcp"),
            created_at: "2026-12-16T00:00:00Z",
          },
        ];
        return { url: "https://linear.app/oauth/authorize?client_id=dcr" };
      }
      if (command === "direct_apps_disconnect") {
        connectedApps = connectedApps.filter((c) => c.id !== args?.id);
        return undefined;
      }
      throw new Error(`Unexpected command ${command}`);
    });
  });

  it("shows Herdr Shell, Provider CLI (read-only), and Remote MCP connect/disconnect", async () => {
    render(<PluginsPage scope={scope} />);

    // Herdr Shell card + toggle
    const herdrCard = await screen.findByRole("button", { name: "herdr.git-panel, Herdr Shell" });
    fireEvent.click(herdrCard);
    fireEvent.click(await screen.findByRole("button", { name: "Disable" }));
    await waitFor(() =>
      expect(env.invoke).toHaveBeenCalledWith("host_plugin_toggle", {
        name: "herdr.git-panel",
        enabled: false,
      }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Plugins" }));

    // Provider CLI skill card (read-only: no Install/Remove/Disable)
    const skillCard = await screen.findByRole("button", { name: "PR Review, Provider CLI" });
    fireEvent.click(skillCard);
    expect(await screen.findByText(/Misty never modifies ~\/\.claude/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Install" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Remove" })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Plugins" }));

    // Remote MCP card: Connect via DCR then Disconnect
    const linearCard = await screen.findByRole("button", { name: "Linear, Remote MCP" });
    fireEvent.click(linearCard);
    fireEvent.click(await screen.findByRole("button", { name: "Connect" }));
    await waitFor(() =>
      expect(env.invoke).toHaveBeenCalledWith("direct_apps_connect", {
        name: "Linear",
        url: "https://mcp.linear.app/mcp",
      }),
    );
    expect(env.openExternalLink).toHaveBeenCalledWith(
      "https://linear.app/oauth/authorize?client_id=dcr",
    );

    const disconnectBtn = await screen.findByRole("button", { name: "Disconnect" });
    fireEvent.click(disconnectBtn);
    const confirm = await screen.findByRole("alertdialog");
    fireEvent.click(within(confirm).getByRole("button", { name: "Disconnect" }));
    await waitFor(() =>
      expect(env.invoke).toHaveBeenCalledWith("direct_apps_disconnect", { id: "conn-linear" }),
    );
  });
});
