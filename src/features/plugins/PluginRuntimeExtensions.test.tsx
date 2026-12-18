import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { BrowserExtensionActions } from "@/features/agents/agent-browser/BrowserExtensionActions";
import {
  registerBrowserActionRenderer,
  setBrowserExtensionActions,
} from "@/shared/lib/plugin_browser_actions";
import { isSafeBrowserMatchPattern } from "./browser_scripts";
import { ENV_RECIPE_WARNING, listEnvRecipeCommands, parseEnvRecipeArtifact } from "./env_recipes";
import { loadPluginFolder } from "./folder";
import { inspect } from "./manifest";
import { EXTERNAL_OAUTH_PROVIDERS } from "./mcp_directory";
import { activatePlugins } from "./PluginRuntime";
import { SpaceBundleBanner } from "./SpaceBundleBanner";

const env = vi.hoisted(() => ({
  invoke: vi.fn(),
}));
vi.mock("@/shared/platform/native_invoke", () => ({ invoke: env.invoke }));
vi.mock("@/features/shortcuts", () => ({
  invokeShortcutCommand: vi.fn(() => true),
  detectShortcutPlatform: () => "macos",
  registerShortcutFallback: () => () => {},
}));

const VALID_DOCKER_RECIPE = JSON.stringify({
  schemaVersion: 1,
  id: "docker-dev",
  name: "Docker Dev",
  description: "Isolated Ubuntu dev container",
  checkoutMode: "orca-worktree",
  create:
    "docker run -d --name misty-dev -v ${MISTY_WORKSPACE_DIR}:/workspace ubuntu:24.04 sleep infinity",
  suspend: "docker pause misty-dev",
  resume: "docker unpause misty-dev",
  destroy: "docker rm -f misty-dev",
});

beforeEach(() => {
  vi.clearAllMocks();
  setBrowserExtensionActions([]);
  env.invoke.mockResolvedValue({ ok: true });
});

afterEach(() => {
  cleanup();
  setBrowserExtensionActions([]);
});

describe("Browser extensions, Docker envRecipes, OAuth providers, and Space bundles", () => {
  it("unlocks all 17/17 Orca points via envRecipes/vmRecipes and extracts verbatim commands", () => {
    const manifest = JSON.stringify({
      manifestVersion: 1,
      id: "docker-env",
      publisher: "acme",
      name: "Docker Env",
      version: "1.0.0",
      engines: { misty: ">=0.4.0" },
      execution: "declarative",
      capabilities: [],
      contributes: {
        envRecipes: [{ path: "recipes/docker-dev.json" }],
      },
    });
    const release = inspect(manifest, "file", {
      "recipes/docker-dev.json": VALID_DOCKER_RECIPE,
    });
    expect(release.unsupported).toEqual([]);
    expect(release.warnings).toContain(ENV_RECIPE_WARNING);
    expect(release.envRecipes).toHaveLength(1);
    const cmds = listEnvRecipeCommands(release.envRecipes[0].recipe);
    expect(cmds.map((c) => c.phase)).toEqual(["create", "suspend", "resume", "destroy"]);

    // Unpaired suspend without resume or unknown keys are rejected
    expect(() =>
      parseEnvRecipeArtifact(
        JSON.stringify({
          schemaVersion: 1,
          id: "bad-recipe",
          name: "Bad",
          create: "docker run ubuntu",
          suspend: "docker pause x",
        }),
      ),
    ).toThrow(/suspend and resume/i);

    expect(() =>
      parseEnvRecipeArtifact(
        JSON.stringify({
          schemaVersion: 1,
          id: "unknown-key",
          name: "Bad",
          create: "docker run ubuntu",
          extra: true,
        }),
      ),
    ).toThrow(/Unknown environment recipe field/i);
  });

  it("validates pageScripts and browserActions, rejects unsafe match patterns, and loads folders", async () => {
    expect(isSafeBrowserMatchPattern("https://github.com/*/pull/*")).toBe(true);
    expect(isSafeBrowserMatchPattern("http://127.0.0.1:3000/*")).toBe(true);
    expect(isSafeBrowserMatchPattern("file:///etc/passwd")).toBe(false);
    expect(isSafeBrowserMatchPattern("<all_urls>")).toBe(false);
    expect(isSafeBrowserMatchPattern("https://*/*")).toBe(false);
    expect(isSafeBrowserMatchPattern("http://example.com/*")).toBe(false);

    const manifestText = JSON.stringify({
      manifestVersion: 1,
      id: "pr-browser",
      publisher: "acme",
      name: "PR Browser",
      version: "1.0.0",
      engines: { misty: ">=0.4.0" },
      execution: "sandboxed-ui",
      capabilities: [{ kind: "browser:pageScript", hosts: ["https://github.com/*"] }],
      contributes: {
        pageScripts: [
          {
            id: "pr-badge",
            matches: ["https://github.com/*/pull/*"],
            entry: "dist/page.js",
            css: "dist/page.css",
            runAt: "document_idle",
          },
        ],
        browserActions: [
          { id: "inspect-pr", title: "Inspect PR", popup: "dist/popup.mjs", ui: "components" },
        ],
        envRecipes: [{ path: "recipes/docker-dev.json" }],
      },
    });
    const enc = new TextEncoder();
    const mkFile = (rel: string, content: string) => ({
      webkitRelativePath: `pr-browser/${rel}`,
      size: content.length,
      text: async () => content,
      arrayBuffer: async () => enc.encode(content).buffer,
    });
    const release = await loadPluginFolder([
      mkFile("misty-extension.json", manifestText),
      mkFile("dist/page.js", "console.log('pr badge');"),
      mkFile("dist/page.css", ".pr-badge { font-weight: 600; }"),
      mkFile("dist/popup.mjs", "export default () => null;"),
      mkFile("recipes/docker-dev.json", VALID_DOCKER_RECIPE),
    ]);
    expect(release.unsupported).toEqual([]);
    expect(release.pageScripts).toHaveLength(1);
    expect(release.browserActions).toHaveLength(1);
    expect(release.browserScriptHosts).toEqual([
      "https://github.com/*",
      "https://github.com/*/pull/*",
    ]);
    expect(release.envRecipes).toHaveLength(1);

    // activatePlugins syncs pageScripts and clears them on dispose (Space switch)
    const dispose = activatePlugins([{ enabled: true, release }], true, "space-scope");
    await waitFor(() =>
      expect(env.invoke).toHaveBeenCalledWith(
        "ext_browser_scripts_sync",
        expect.objectContaining({
          installId: release.key,
          scripts: [
            expect.objectContaining({
              id: "pr-badge",
              runAt: "document_idle",
              code: "console.log('pr badge');",
              css: ".pr-badge { font-weight: 600; }",
            }),
          ],
        }),
      ),
    );
    dispose();
    await waitFor(() =>
      expect(env.invoke).toHaveBeenCalledWith("ext_browser_scripts_sync", {
        installId: release.key,
        scripts: [],
      }),
    );
  });

  it("renders BrowserExtensionActions in normal tabs and hides them in private tabs", () => {
    const unregister = registerBrowserActionRenderer((action) => (
      <div>Popup content for {action.title}</div>
    ));
    setBrowserExtensionActions([
      {
        actionKey: "file.pr:browser:inspect",
        panelKey: "file.pr:browser:inspect",
        pluginKey: "file.pr",
        pluginName: "PR Browser",
        id: "inspect",
        title: "Inspect PR",
        ui: "components",
        entry: "dist/popup.mjs",
        assets: {},
      },
    ]);

    try {
      const { rerender } = render(<BrowserExtensionActions isPrivate={true} />);
      expect(screen.queryByRole("button", { name: "Inspect PR" })).toBeNull();

      rerender(<BrowserExtensionActions isPrivate={false} />);
      const btn = screen.getByRole("button", { name: "Inspect PR" });
      fireEvent.click(btn);
      expect(screen.getByText("Popup content for Inspect PR")).toBeTruthy();
    } finally {
      unregister();
    }
  });

  it("renders SpaceBundleBanner for un-installed pinned extensions without auto-installing", () => {
    const onReview = vi.fn();
    const commit = "a".repeat(40);
    const contentHash = "b".repeat(64);
    const items = [
      {
        source: "catalog" as const,
        id: "stablyai.tokyo-night",
        version: "1.0.0",
        commit,
        contentHash,
        reason: "Shared Space theme",
      },
      {
        source: "catalog" as const,
        id: "already-installed",
        version: "1.0.0",
        commit,
        contentHash,
        reason: "Should be filtered out",
      },
    ];
    const installed = [
      {
        enabled: true,
        release: inspect(
          JSON.stringify({
            manifestVersion: 2,
            execution: "declarative",
            id: "already-installed",
            name: "Already",
            version: "1.0.0",
            engines: { orca: ">=1.4.300" },
            capabilities: [],
            contributes: {
              commands: [{ id: "c1", title: "Tasks", action: "view.tasks" }],
            },
          }),
          "file",
        ),
      },
    ];

    render(
      <SpaceBundleBanner
        spaceId="space_123"
        items={items}
        installed={installed}
        busy={false}
        onReview={onReview}
      />,
    );
    expect(screen.getByText(/Space recommended extensions \(1\)/)).toBeTruthy();
    expect(screen.getByText(/stablyai\.tokyo-night/)).toBeTruthy();
    expect(screen.queryByText(/already-installed/)).toBeNull();
    expect(onReview).not.toHaveBeenCalled();

    fireEvent.click(screen.getByRole("button", { name: "Review" }));
    expect(onReview).toHaveBeenCalledWith(items[0]);
  });

  it("aligns EXTERNAL_OAUTH_PROVIDERS with all 12 server providers", () => {
    expect(EXTERNAL_OAUTH_PROVIDERS.map((p) => p.id)).toEqual([
      "github",
      "gitlab",
      "bitbucket",
      "azure_devops",
      "gitea",
      "linear",
      "jira",
      "slack",
      "discord",
      "telegram",
      "lark",
      "google",
    ]);
  });
});
